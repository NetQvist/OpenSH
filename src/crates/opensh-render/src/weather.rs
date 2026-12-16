//! Weather and the night sky (`documentation/rendering/weather.md`, "Weather and night"): the
//! renderer's inputs ([`Weather`], [`NightSky`], [`WeatherSettings`]), the mapping from the
//! mission's weather levels ([`Weather::from_mission`]), and the CPU side of the shading:
//! the lighting under clouds and by the moon, and the uniform block that `weather.wgsl`
//! reads.
//!
//! Engine-neutral like the rest of the renderer: directions in the engine frame (ADR 0011,
//! +Y up, north −Z, east +X), metres, seconds. Sun and moon positions come from the caller
//! (the game uses `opensh-core::astro`); [`celestial_rotation`] turns latitude and local
//! sidereal time into the star field's orientation.
//!
//! Values come, in this order of precedence, from the data, the user's observations of the
//! original, history and physics, and guesses; each constant says which.

use std::f32::consts::PI;
use std::str::FromStr;

use bytemuck::{Pod, Zeroable};
use glam::{DVec2, Mat3, Vec2, Vec3};
use opensh_core::fog_patches::FogPatches;
use opensh_core::visibility;

use crate::scene::{Background, ColorSpace, Lighting, TextureData};
use crate::sky::{self, MIN_ALTITUDE, SkyDesc};

/// What falls from the clouds.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum PrecipitationKind {
    /// Nothing.
    #[default]
    None,
    /// Rain: streaks, ripples on the sea, wet surfaces.
    Rain,
    /// Snow: slow drifting flakes.
    Snow,
}

/// The cloud deck's kind, which picks the texture, the base height and how thick it is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum CloudKind {
    /// Broken fair-weather cloud (the data's partial-cloud texture).
    #[default]
    Broken,
    /// A grey stratus deck (the data's overcast texture).
    Overcast,
    /// A dark, thick rain deck (nimbostratus).
    Storm,
}

impl CloudKind {
    /// Optical depth of the densest part of the deck. *Guess* within the usual ranges of
    /// meteorology (fair cumulus about 5–15, stratus 10–30, nimbostratus 50 and more).
    pub fn optical_depth(self) -> f32 {
        match self {
            Self::Broken => 10.0,
            Self::Overcast => 24.0,
            Self::Storm => 60.0,
        }
    }

    /// Typical cloud base above sea level in metres. *Guess.*
    pub fn base_m(self) -> f32 {
        match self {
            Self::Broken => 1500.0,
            Self::Overcast => 700.0,
            Self::Storm => 450.0,
        }
    }

    /// The next heavier deck (Storm stays Storm).
    pub fn heavier(self) -> Self {
        match self {
            Self::Broken => Self::Overcast,
            Self::Overcast | Self::Storm => Self::Storm,
        }
    }

    /// One tile of the cloud texture in metres. *Guess* (cells of about a kilometre).
    fn tile_m(self) -> f32 {
        match self {
            Self::Broken => 7000.0,
            Self::Overcast | Self::Storm => 12_000.0,
        }
    }
}

/// The weather the renderer draws. Gameplay visibility is the simulation's: hand it
/// [`Weather::effective_visibility_m`] so what is seen matches what is detected
/// (`instructions/rendering.md`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Weather {
    /// Share of the sky covered by cloud, 0 (clear) … 1 (overcast).
    pub cloud_cover: f32,
    /// Deck kind.
    pub cloud_kind: CloudKind,
    /// Blend 0..1 from `cloud_kind` towards the next heavier kind (Broken → Overcast →
    /// Storm): optical depth and texture blend follow it, so a changing deck does not pop
    /// (the map's tile stays `cloud_kind`'s). 0 for a settled deck.
    pub cloud_mix: f32,
    /// Cloud base above sea level (m).
    pub cloud_base_m: f32,
    /// Meteorological visibility at sea level from fog and haze alone (m): where a dark
    /// object keeps 2 % of its contrast (Koschmieder). Precipitation and spray reduce it
    /// further ([`Self::effective_visibility_m`]).
    pub visibility_m: f32,
    /// Depth of the fog or haze layer (m, exponential scale height): low for sea fog, about
    /// a kilometre for haze.
    pub fog_height_m: f32,
    /// What falls.
    pub precipitation: PrecipitationKind,
    /// Precipitation strength 0 … 1 (1 = heavy).
    pub precipitation_intensity: f32,
    /// Wet surfaces 0 … 1 (darker, glossier); follows the rain, may lag behind it.
    pub wetness: f32,
    /// Wind: the velocity the air moves with near the sea (m/s, engine frame, y ignored).
    /// Drifts the clouds and slants rain and snow; strong wind lifts spray haze.
    pub wind: Vec3,
    /// Animation clock in seconds (falling rain and snow, drifting clouds): the simulation
    /// time, any origin. Held as `f64` so long sessions stay smooth.
    pub time_s: f64,
    /// World position (x, z, metres) of the render frame's origin, so the clouds stay put
    /// in the world when the origin is moved (ADR 0014). Zero for a fixed frame.
    pub origin: DVec2,
    /// The fog patches (`opensh_core::fog_patches`, the simulation's): the fog layer is
    /// thickened and thinned by position by them, relative to [`Self::fog_reference`]
    /// (`documentation/rendering/weather.md`, "Fog patches"). [`FogPatches::NONE`]: one fog
    /// everywhere.
    pub fog_patches: FogPatches,
    /// World position (x, z, metres) where [`Self::visibility_m`] is the fog's (the
    /// player's boat, whose fog the weather gives): the drawn fog there is that
    /// visibility, elsewhere that times `fog_patches.factor(p) / fog_patches.factor(this)`.
    pub fog_reference: DVec2,
}

impl Default for Weather {
    /// Clear, 20 km visibility, a light breeze.
    fn default() -> Self {
        Self::preset(WeatherPreset::Clear)
    }
}

/// Named weather for tools and tests.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WeatherPreset {
    /// No cloud, clear air.
    Clear,
    /// Broken cloud.
    Partly,
    /// Overcast, no rain.
    Overcast,
    /// Thick fog (500 m).
    Fog,
    /// Overcast with moderate rain.
    Rain,
    /// A gale with heavy rain under a dark deck.
    Storm,
    /// Overcast with moderate snow.
    Snow,
}

impl FromStr for WeatherPreset {
    type Err = String;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        Ok(match s.to_ascii_lowercase().as_str() {
            "clear" => Self::Clear,
            "partly" | "partial" | "broken" => Self::Partly,
            "overcast" => Self::Overcast,
            "fog" => Self::Fog,
            "rain" => Self::Rain,
            "storm" => Self::Storm,
            "snow" => Self::Snow,
            _ => {
                return Err(format!(
                    "unknown weather {s:?}: clear, partly, overcast, fog, rain, storm or snow"
                ));
            }
        })
    }
}

/// The mission file's starting weather (`[Mission]` keys `Fog`, `Clouds`, `Precip`,
/// `WindHeading`, `WindSpeed`, `SeaType`; `notes/formats/mis/sections.md`) as plain numbers, so the
/// renderer does not depend on the simulation crate.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct MissionWeather {
    /// `Fog` 0..3.
    pub fog: i64,
    /// `Clouds` 0..2.
    pub clouds: i64,
    /// `Precip` 0..2.
    pub precip: i64,
    /// `WindHeading`, compass degrees, taken as the direction the wind blows towards (as
    /// the game's sea does; from or towards is not known).
    pub wind_heading_deg: f64,
    /// `WindSpeed`, m/s.
    pub wind_speed: f64,
    /// `SeaType` (0 Atlantic, 80 Mediterranean, 150 Arctic colour table), if known.
    pub sea_type: Option<i64>,
    /// Month 1..12 of the mission date, if known (for snow).
    pub month: Option<u32>,
}

/// Visibility in metres for the mission's `Fog` levels 0..3: the shared table
/// (`opensh_core::visibility::FOG_LEVEL_VISIBILITY_M`, also the simulation's), as `f32`.
pub const FOG_LEVEL_VISIBILITY_M: [f32; 4] = {
    let v = visibility::FOG_LEVEL_VISIBILITY_M;
    [v[0] as f32, v[1] as f32, v[2] as f32, v[3] as f32]
};
/// Scale height of the haze (fog level 0) and of sea fog (levels 1..3), metres. *Guess.*
pub const HAZE_HEIGHT_M: f32 = 400.0;
/// See [`HAZE_HEIGHT_M`].
pub const SEA_FOG_HEIGHT_M: f32 = 200.0;
/// Cloud cover for the mission's `Clouds` levels 0..2, named Clear, Partial, Overcast in
/// the menu text (data: strings 4110–4112); the fractions are the natural reading.
pub const CLOUD_LEVEL_COVER: [f32; 3] = [0.0, 0.5, 1.0];
/// Precipitation intensity for `Precip` levels 0..2: the shared table
/// (`opensh_core::visibility::PRECIP_LEVEL_INTENSITY`), as `f32`.
pub const PRECIP_LEVEL_INTENSITY: [f32; 3] = {
    let v = visibility::PRECIP_LEVEL_INTENSITY;
    [v[0] as f32, v[1] as f32, v[2] as f32]
};

impl Weather {
    /// A named weather (wind along the engine's −Z, "north").
    pub fn preset(p: WeatherPreset) -> Self {
        let base = Self {
            cloud_cover: 0.0,
            cloud_kind: CloudKind::Broken,
            cloud_mix: 0.0,
            cloud_base_m: CloudKind::Broken.base_m(),
            visibility_m: FOG_LEVEL_VISIBILITY_M[0],
            fog_height_m: HAZE_HEIGHT_M,
            precipitation: PrecipitationKind::None,
            precipitation_intensity: 0.0,
            wetness: 0.0,
            wind: Vec3::new(0.0, 0.0, -5.0),
            time_s: 0.0,
            origin: DVec2::ZERO,
            fog_patches: FogPatches::NONE,
            fog_reference: DVec2::ZERO,
        };
        let deck = |kind: CloudKind, cover: f32, w: Self| Self {
            cloud_cover: cover,
            cloud_kind: kind,
            cloud_base_m: kind.base_m(),
            ..w
        };
        match p {
            WeatherPreset::Clear => base,
            WeatherPreset::Partly => deck(CloudKind::Broken, 0.5, base),
            WeatherPreset::Overcast => deck(CloudKind::Overcast, 1.0, base),
            WeatherPreset::Fog => Self {
                visibility_m: FOG_LEVEL_VISIBILITY_M[3],
                fog_height_m: SEA_FOG_HEIGHT_M,
                wind: Vec3::new(0.0, 0.0, -2.0),
                ..deck(CloudKind::Overcast, 0.6, base)
            },
            WeatherPreset::Rain => Self {
                precipitation: PrecipitationKind::Rain,
                precipitation_intensity: 0.5,
                wetness: 0.8,
                wind: Vec3::new(0.0, 0.0, -8.0),
                ..deck(CloudKind::Overcast, 1.0, base)
            },
            WeatherPreset::Storm => Self {
                visibility_m: FOG_LEVEL_VISIBILITY_M[1],
                fog_height_m: SEA_FOG_HEIGHT_M,
                precipitation: PrecipitationKind::Rain,
                precipitation_intensity: 1.0,
                wetness: 1.0,
                wind: Vec3::new(0.0, 0.0, -15.0),
                ..deck(CloudKind::Storm, 1.0, base)
            },
            WeatherPreset::Snow => Self {
                precipitation: PrecipitationKind::Snow,
                precipitation_intensity: 0.5,
                wind: Vec3::new(0.0, 0.0, -6.0),
                ..deck(CloudKind::Overcast, 1.0, base)
            },
        }
    }

    /// The weather a mission starts with (`notes/formats/mis/README.md`; mapping and confidence in
    /// `documentation/rendering/weather.md`, "Weather and night"). Out-of-range levels are clamped.
    /// Precipitation always comes from a deck: with `Precip` > 0 the cover is at least 0.85,
    /// overcast for medium and a storm deck for heavy. Snow instead of rain in the Arctic
    /// sea type from October to May (*guess*: the data has no temperature).
    pub fn from_mission(m: &MissionWeather) -> Self {
        let level = |v: i64, n: usize| v.clamp(0, n as i64 - 1) as usize;
        let fog = level(m.fog, FOG_LEVEL_VISIBILITY_M.len());
        let clouds = level(m.clouds, CLOUD_LEVEL_COVER.len());
        let precip = level(m.precip, PRECIP_LEVEL_INTENSITY.len());
        let mut cover = CLOUD_LEVEL_COVER[clouds];
        let mut kind = if clouds >= 2 {
            CloudKind::Overcast
        } else {
            CloudKind::Broken
        };
        let intensity = PRECIP_LEVEL_INTENSITY[precip];
        let mut precipitation = PrecipitationKind::None;
        if precip > 0 {
            cover = cover.max(0.85);
            kind = if precip >= 2 {
                CloudKind::Storm
            } else {
                CloudKind::Overcast
            };
            precipitation =
                match visibility::Precipitation::of_mission(m.precip, m.sea_type, m.month) {
                    visibility::Precipitation::Snow => PrecipitationKind::Snow,
                    _ => PrecipitationKind::Rain,
                };
        }
        let speed = if m.wind_speed.is_finite() {
            m.wind_speed.max(0.0) as f32
        } else {
            0.0
        };
        let heading = if m.wind_heading_deg.is_finite() {
            m.wind_heading_deg.to_radians() as f32
        } else {
            0.0
        };
        Self {
            cloud_cover: cover,
            cloud_kind: kind,
            cloud_mix: 0.0,
            cloud_base_m: kind.base_m(),
            visibility_m: FOG_LEVEL_VISIBILITY_M[fog],
            fog_height_m: if fog == 0 {
                HAZE_HEIGHT_M
            } else {
                SEA_FOG_HEIGHT_M
            },
            precipitation,
            precipitation_intensity: intensity,
            wetness: if precipitation == PrecipitationKind::Rain {
                0.5 + 0.5 * intensity
            } else {
                0.0
            },
            wind: Vec3::new(heading.sin(), 0.0, -heading.cos()) * speed,
            time_s: 0.0,
            origin: DVec2::ZERO,
            fog_patches: FogPatches::NONE,
            fog_reference: DVec2::ZERO,
        }
    }

    /// Extinction coefficients at sea level (1/m) of the fog/haze, the precipitation and
    /// the wind's spray, each over the clear air's own.
    /// (`opensh_core::visibility::extinctions`, the simulation's too.)
    fn extinctions(&self) -> (f32, f32, f32) {
        let (f, p, s) = visibility::extinctions(
            f64::from(self.visibility_m),
            self.core_precipitation(),
            f64::from(self.precipitation_intensity),
            f64::from(self.wind.x.hypot(self.wind.z)),
        );
        (f as f32, p as f32, s as f32)
    }

    fn core_precipitation(&self) -> visibility::Precipitation {
        match self.precipitation {
            PrecipitationKind::None => visibility::Precipitation::None,
            PrecipitationKind::Rain => visibility::Precipitation::Rain,
            PrecipitationKind::Snow => visibility::Precipitation::Snow,
        }
    }

    /// The visibility at sea level from everything together (m): what the simulation's
    /// visual sensors use (`opensh_core::visibility::effective_visibility_m`), so the
    /// picture and detection agree.
    pub fn effective_visibility_m(&self) -> f32 {
        visibility::effective_visibility_m(
            f64::from(self.visibility_m),
            self.core_precipitation(),
            f64::from(self.precipitation_intensity),
            f64::from(self.wind.x.hypot(self.wind.z)),
        ) as f32
    }

    /// Mean transmittance of the deck for direct light (0 under a full thick deck).
    pub fn mean_cloud_transmittance(&self) -> f32 {
        let cover = self.cloud_cover.clamp(0.0, 1.0);
        1.0 - cover * (1.0 - (-self.cloud_optical_depth()).exp())
    }

    /// The deck's optical depth, blended by [`Weather::cloud_mix`].
    pub fn cloud_optical_depth(&self) -> f32 {
        let (a, b) = (self.cloud_kind, self.cloud_kind.heavier());
        let t = self.cloud_mix.clamp(0.0, 1.0);
        a.optical_depth() + (b.optical_depth() - a.optical_depth()) * t
    }

    /// The overcast texture's share of the deck (0 broken texture, 1 overcast), blended
    /// by [`Weather::cloud_mix`].
    pub fn overcast_blend(&self) -> f32 {
        let of = |k: CloudKind| if k == CloudKind::Broken { 0.0 } else { 1.0 };
        let (a, b) = (of(self.cloud_kind), of(self.cloud_kind.heavier()));
        a + (b - a) * self.cloud_mix.clamp(0.0, 1.0)
    }

    /// The deck of a continuous `deck` value (0 broken, 1 overcast, 2 storm): the kind and
    /// the blend towards the next ([`Weather::cloud_mix`]).
    pub fn deck_of(deck: f32) -> (CloudKind, f32) {
        let d = if deck.is_finite() {
            deck.clamp(0.0, 2.0)
        } else {
            0.0
        };
        if d >= 2.0 {
            (CloudKind::Storm, 0.0)
        } else if d >= 1.0 {
            (CloudKind::Overcast, d - 1.0)
        } else {
            (CloudKind::Broken, d)
        }
    }
}

/// Depth of the spray layer (m; its visibility is `opensh_core::visibility`'s
/// `SPRAY_VISIBILITY_M`). *Guess.*
const SPRAY_HEIGHT_M: f32 = 25.0;

/// The night sky: the moon and the stars' orientation.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct NightSky {
    /// Unit direction towards the moon (engine frame), e.g. from `astro::sky_state`'s
    /// `moon.direction()`; below the horizon is fine (no moon then). The phase follows
    /// from this and the sun direction.
    pub moon_direction: Vec3,
    /// Rotation from the celestial equatorial frame (x: right ascension 0 h on the equator,
    /// y: 6 h, z: north celestial pole) to the engine frame: [`celestial_rotation`].
    pub celestial_to_world: Mat3,
    /// Apparent radius of the moon's disc (rad). Art direction like the sun's: the real
    /// moon is 0.0045 rad (0.26°); [`DEFAULT_MOON_RADIUS_DEG`] draws it twice as large.
    pub moon_angular_radius: f32,
    /// Multiple of the moon's light on the scene (not its disc): 1 normally; a data set's
    /// moon light multiplier under the sky's cover (`opensh_sim::sensors::factors::
    /// NightLook::moon_light`, OAE).
    pub moon_light_scale: f32,
}

/// Default apparent moon radius in degrees (twice the real moon, like the sun's disc).
pub const DEFAULT_MOON_RADIUS_DEG: f32 = 0.5;

impl NightSky {
    /// The night sky at `latitude_deg` with local sidereal time `lst_deg` (Greenwich
    /// sidereal time + east longitude) and the moon along `moon_direction`.
    pub fn new(moon_direction: Vec3, latitude_deg: f64, lst_deg: f64) -> Self {
        Self {
            moon_direction: moon_direction.try_normalize().unwrap_or(Vec3::NEG_Y),
            celestial_to_world: celestial_rotation(latitude_deg, lst_deg),
            moon_angular_radius: DEFAULT_MOON_RADIUS_DEG.to_radians(),
            moon_light_scale: 1.0,
        }
    }
}

/// Rotation from equatorial coordinates (x: RA 0 h, y: RA 6 h, z: north celestial pole)
/// to the engine frame (east +X, up +Y, north −Z) for an observer at `latitude_deg` when the
/// local sidereal time is `lst_deg`: hour angle = LST − RA; elevation and azimuth by the
/// standard spherical astronomy transform (Meeus, ch. 13).
pub fn celestial_rotation(latitude_deg: f64, lst_deg: f64) -> Mat3 {
    let (sp, cp) = latitude_deg.to_radians().sin_cos();
    let (sl, cl) = lst_deg.to_radians().sin_cos();
    // For e = (x, y, z): cos δ cos H = x cos L + y sin L; cos δ sin H = x sin L − y cos L.
    // east = −cos δ sin H; north = cos φ sin δ − sin φ cos δ cos H;
    // up = sin φ sin δ + cos φ cos δ cos H. Engine: (east, up, −north).
    let image = |x: f64, y: f64, z: f64| {
        let cos_h = x * cl + y * sl;
        let sin_h = x * sl - y * cl;
        let east = -sin_h;
        let north = cp * z - sp * cos_h;
        let up = sp * z + cp * cos_h;
        Vec3::new(east as f32, up as f32, -north as f32)
    };
    Mat3::from_cols(
        image(1.0, 0.0, 0.0),
        image(0.0, 1.0, 0.0),
        image(0.0, 0.0, 1.0),
    )
}

/// Moon brightness relative to full at phase angle `alpha_deg` (0 = full, 180 = new):
/// the standard magnitude–phase law m(α) = m₀ + 0.026|α| + 4·10⁻⁹ α⁴ (Allen, *Astrophysical
/// Quantities*; physics).
pub fn moon_phase_brightness(alpha_deg: f32) -> f32 {
    let a = alpha_deg.abs().min(180.0);
    10f32.powf(-0.4 * (0.026 * a + 4e-9 * a.powi(4)))
}

/// Phase angle of the moon in degrees from the two directions (sun at infinity): the
/// angle at the moon between the sun and the observer.
pub fn moon_phase_angle_deg(sun: Vec3, moon: Vec3) -> f32 {
    sun.dot(-moon).clamp(-1.0, 1.0).acos().to_degrees()
}

/// The full moon's illuminance relative to the sun's (physics: about 0.25 lux against
/// 1.2·10⁵ lux). Used for the moon's disc, so it is as faint as the real one by day.
const MOON_SUN_RATIO: f32 = 2.1e-6;
/// The full moon's illuminance for lighting, relative to the top-of-atmosphere sun:
/// *art direction* (about 190× the real ratio), standing in for the dark-adapted eye so a
/// moonlit night reads within the exposure limits (`ExposureSettings::max_ev`) instead of
/// black. Tuned on the screenshots in `documentation/rendering/weather.md`, then lowered
/// from 450× as the original's nights show no moonlit scene at all (observed by an agent
/// playing the original stock game: its bridge at 22:00 on 15 January 1941, moon two days
/// past full, lit by nothing).
const MOON_LIGHT_RATIO: f32 = 4.0e-4;
/// Colour of moonlight (slightly warmer than the sun's spectrum; physics: the lunar
/// albedo rises towards red).
const MOON_TINT: Vec3 = Vec3::new(1.0, 0.96, 0.90);
/// Radiance of the moonless night sky (airglow and starlight), per unit of the sun's
/// top-of-atmosphere illuminance. *Art direction*: with the exposure limit, the
/// observed night sky of the original (about sRGB 4,5,7, `notes/observed/presentation/environment.md`);
/// its blue lowered (2.5 to 2.0) after the daylight comparison's nights, near-grey in the
/// original (`notes/observed/presentation/daylight.md`).
const NIGHT_SKY_RATIO: Vec3 = Vec3::new(1.4e-5, 1.6e-5, 2.0e-5);
/// Twilight glow at a sun 4° below the horizon, per unit of the sun's top-of-atmosphere
/// illuminance, and its fall per degree lower ([`twilight_glow`]). *Art direction*, fitted
/// to the daylight comparison with the original (observed by an agent playing the original
/// stock game, `notes/observed/presentation/daylight.md`): at 03:00 (sun about 9° down) the
/// whole picture is blue-grey with the sky about 36, 50, 62, at 04:00 (2.4° down) about
/// 50, 63, 81; our clear-sky model gives the sky almost nothing below 6°.
const TWILIGHT_AT_4: f32 = 1.5e-3;
/// See [`TWILIGHT_AT_4`].
const TWILIGHT_FALL_PER_DEG: f32 = 1.35;
/// Sun elevations (degrees) between which the twilight glow ends: the original's 22:00
/// (sun 13° down at the comparison's fitted position) is night, its 03:00 (9.5° down) still
/// blue-grey.
const TWILIGHT_END_DEG: (f32, f32) = (-12.5, -10.0);
/// The twilight glow's extra brightness in the sky itself (the dome and its reflection in
/// the sea, not the ambient or the water body), at most ([`twilight_sky_gain`]). *Our fit*:
/// at 21:00 (sun 6.9° down) the original's sky is a bright blue-grey (86, 108, 120) over a
/// dark near sea (36, 47, 54), its far sea reflecting that sky (76, 82, 89); our glow lit
/// sky and sea alike. The sea's reflection takes more of it (`ocean.wgsl`,
/// `TWILIGHT_REFLECTION_*`); 4 before the far sea was fitted, raised to keep the sky's
/// brightness as the brighter sea lowered the exposure.
const TWILIGHT_SKY_GAIN: f32 = 5.0;

/// The sky's gain on the twilight glow ([`TWILIGHT_SKY_GAIN`]) for a sun at `sun_y` (sine of
/// its elevation): 1 down to 3° below the horizon, the full gain from 6.5° to 7.7°, back to
/// 1 by 10° (the original's 04:00 and 03:00 skies need none).
pub fn twilight_sky_gain(sun_y: f32) -> f32 {
    let e = sun_y.clamp(-1.0, 1.0).asin().to_degrees();
    let smooth = |a: f32, b: f32, x: f32| {
        let t = ((x - a) / (b - a)).clamp(0.0, 1.0);
        t * t * (3.0 - 2.0 * t)
    };
    let bump = (1.0 - smooth(-6.5, -3.0, e)) * smooth(-10.0, -7.7, e);
    1.0 + (TWILIGHT_SKY_GAIN - 1.0) * bump
}

/// Radiance of the twilight glow (per unit of the sun's top-of-atmosphere illuminance) for
/// the sun's height `sun_y` (sine of its elevation), in the hue of the data's haze colour
/// `haze` (the tables' `FogColor` by sun height, [`haze_light`]'s share of it): a
/// direction-less lift of the sky, the water's reflections and the ambient through
/// nautical twilight, where the clear-sky model is far darker than the original's sky. It
/// fades out as the sun rises above the horizon (the model's own sky takes over) and below
/// [`TWILIGHT_END_DEG`].
pub fn twilight_glow(sun_y: f32, haze: Option<Vec3>) -> Vec3 {
    let e = sun_y.clamp(-1.0, 1.0).asin().to_degrees();
    let smooth = |a: f32, b: f32, x: f32| {
        let t = ((x - a) / (b - a)).clamp(0.0, 1.0);
        t * t * (3.0 - 2.0 * t)
    };
    let fade = smooth(TWILIGHT_END_DEG.0, TWILIGHT_END_DEG.1, e) * (1.0 - smooth(-2.0, 2.0, e));
    if fade <= 0.0 {
        return Vec3::ZERO;
    }
    let level = TWILIGHT_AT_4 * TWILIGHT_FALL_PER_DEG.powf(e + 4.0) * fade;
    haze.map_or(Vec3::ONE, haze_hue) * level
}

/// Star brightness: radiance × solid angle of a magnitude-0 star per unit of the sun's
/// top-of-atmosphere illuminance. *Art direction* (about 4000× the real ratio), so the
/// brightest stars show as near-white points at the night exposure, as observed.
const STAR_RATIO: f32 = 4.0e-7;

/// How the clouds are drawn (a graphics option of our own; `documentation/rendering/
/// clouds.md`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum CloudQuality {
    /// No clouds (no deck, no cloud shadows).
    Off,
    /// The 2.5D deck on a sphere shell at the cloud base (`weather.md`, "Shading").
    #[default]
    Flat,
    /// The main view's sky shows a ray-marched cloud layer over the same cloud map
    /// (`pass::clouds`); reflections, shadows and the light under the clouds keep the deck.
    Volumetric,
}

impl CloudQuality {
    /// Any clouds are drawn.
    pub fn on(self) -> bool {
        self != Self::Off
    }
}

impl FromStr for CloudQuality {
    type Err = String;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        Ok(match s.to_ascii_lowercase().as_str() {
            "off" | "none" => Self::Off,
            "flat" | "deck" => Self::Flat,
            "volumetric" | "volume" => Self::Volumetric,
            _ => return Err(format!("unknown clouds {s:?}: off, flat or volumetric")),
        })
    }
}

/// Quality and on/off switches for the weather's costs (`Renderer::set_weather_settings`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct WeatherSettings {
    /// How the clouds (sky, reflections) and their shadows are drawn.
    pub clouds: CloudQuality,
    /// Particle count multiplier for rain and snow (0 = no particles; 1 = default).
    pub precipitation_density: f32,
    /// Rain rings on the sea.
    pub rain_ripples: bool,
    /// Draw the stars.
    pub stars: bool,
    /// Thicken and thin the fog by position (the fog patches, [`Weather::fog_patches`]);
    /// off: the weather's fog everywhere.
    pub fog_patches: bool,
}

impl Default for WeatherSettings {
    fn default() -> Self {
        Self {
            clouds: CloudQuality::Flat,
            precipitation_density: 1.0,
            rain_ripples: true,
            stars: true,
            fog_patches: true,
        }
    }
}

impl WeatherSettings {
    /// The cheap path: the flat cloud deck, no particles, ripples, stars or fog patches
    /// (an even fog and the light stay).
    pub const LOW: Self = Self {
        clouds: CloudQuality::Flat,
        precipitation_density: 0.0,
        rain_ripples: false,
        stars: false,
        fog_patches: false,
    };

    fn sanitized(self) -> Self {
        Self {
            precipitation_density: if self.precipitation_density.is_finite() {
                self.precipitation_density.clamp(0.0, 4.0)
            } else {
                1.0
            },
            ..self
        }
    }
}

/// Most rain streaks (heavy rain, density 1) and snow flakes drawn around the camera.
/// Rain: *fit to the observation* (the original's rain is very many short streaks evenly
/// over the picture; `notes/observed/presentation/daylight.md`, "Rain streaks").
pub(crate) const MAX_RAIN_DROPS: f32 = 80_000.0;
pub(crate) const MAX_SNOW_FLAKES: f32 = 16_000.0;
/// Precipitation clock wrap (s): long enough that the repeat is never seen.
const TIME_WRAP_S: f64 = 3600.0;
/// Clouds drift faster than the wind at the sea (wind grows with height). *Guess.*
const CLOUD_DRIFT_FACTOR: f64 = 1.5;
/// The macro noise of the cloud map repeats every this many tiles.
const MACRO_TILES: f64 = 4.0;

/// `Weather` block of the frame uniforms (`frame.wgsl`), 22 × vec4.
#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq, Pod, Zeroable)]
pub(crate) struct WeatherUniforms {
    /// Extinction at sea level and scale height of the fog (x, y) and precipitation (z, w).
    pub fog: [f32; 4],
    /// x, y: spray extinction and height; z: 1 = weather on (fog applied); w unused.
    pub fog2: [f32; 4],
    /// rgb: isotropic in-scattered radiance of the fog; w: share of the sun forward-
    /// scattered (single scattering albedo × mean cloud transmittance).
    pub fog_light: [f32; 4],
    /// Cover, base (m), optical depth, overcast blend (0 broken texture, 1 overcast).
    pub clouds: [f32; 4],
    /// xy: texture offset (tiles), z: 1 / tile size (1/m), w: 1 = clouds drawn.
    pub cloud_map: [f32; 4],
    /// xy: macro noise offset (macro tiles); z: mean sun transmittance; w: the twilight
    /// glow's gain in the sky and its reflections, minus 1 ([`twilight_sky_gain`]).
    pub cloud_map2: [f32; 4],
    /// rgb: irradiance on the top of the deck (sun, sky, moon).
    pub cloud_light: [f32; 4],
    /// rgb: direct sun illuminance at the deck.
    pub cloud_sun: [f32; 4],
    /// xyz: unit direction to the moon; w: cos of its disc radius (0 = no moon).
    pub moon_dir: [f32; 4],
    /// rgb: moonlight at the ground (before clouds); w: radiance of the full disc.
    pub moon_light: [f32; 4],
    /// rgb: mean radiance of the moonlit sky; w: moon illuminance above the air (for the
    /// sky pass's moonlit atmosphere).
    pub moon_sky: [f32; 4],
    /// Celestial → world rotation columns; `stars_x.w`: star brightness (0 = off);
    /// `stars_y.w`: how much the sky pass dims the overcast sky (1 − [`OVERCAST_SKY_SEEN`] at
    /// full share, 0 for none).
    pub stars_x: [f32; 4],
    pub stars_y: [f32; 4],
    pub stars_z: [f32; 4],
    /// rgb: radiance of the moonless night sky and the twilight glow; w: luminance of the
    /// sky just above the horizon, glow and clouds included (the sea glint's soft cap).
    pub night_sky: [f32; 4],
    /// Kind (0 none, 1 rain, 2 snow), intensity, wetness, clock (s, wrapped).
    pub precip: [f32; 4],
    /// xyz: wind velocity (m/s); w: rain ripple strength on the sea.
    pub wind: [f32; 4],
    /// rgb: hue of the outdoor fill light ([`fill_hue`], luminance 1); w: 1 = set.
    pub fill_tint: [f32; 4],
    /// The cloud transition wipe (`weather.wgsl` `wx_overcast_share`): x 1 = the data's
    /// mask is set ([`WeatherState::cloud_wipe_span_m`]); y, z: the unit direction the
    /// change sweeps along (x, z: with the wind); w: 1 / the mask's span (1/m).
    pub wipe: [f32; 4],
    /// The data's clear-weather cloud layer (`weather.wgsl` `wx_thin_depth`): x its share
    /// of the sky's look (0 = not drawn, [`thin_cloud_share`]); y: the fog's share
    /// ([`fog_share`]), by which the data sky's clouds fade into the fog; zw unused.
    pub thin: [f32; 4],
    /// The data's cloud layer on the cloud dome (`weather.wgsl` `wx_layer`, under the
    /// data's sky): x the weather type in force (its cloud texture's layer), y the share
    /// of the next type (wiped through the transition mask), z the layer's mean opacity,
    /// w 1 = drawn (the clouds' source for the sky, the sea's reflection and the shadows).
    pub layer: [f32; 4],
}

impl WeatherUniforms {
    /// Every weather term off (the frame looks as without weather).
    pub fn off() -> Self {
        let mut u = Self::zeroed();
        u.cloud_map2[2] = 1.0;
        u
    }
}

/// Cache of the moonlit sky (a sky-dome integral) by quantised moon elevation.
#[derive(Debug, Clone, Copy, Default)]
struct MoonSkyCache {
    key: Option<i32>,
    /// Sky irradiance per unit moon illuminance above the air.
    irradiance: Vec3,
}

/// The renderer's weather state ([`crate::Renderer::set_weather`] and friends).
#[derive(Debug, Clone, Default)]
pub(crate) struct WeatherState {
    pub weather: Option<Weather>,
    pub night: Option<NightSky>,
    /// The data's horizon haze colour (sRGB, [`crate::WaterLook::haze`]): the fog takes its
    /// hue ([`haze_light`]).
    pub haze: Option<Vec3>,
    /// The data's ambient light colour (sRGB, [`crate::WaterLook::ambient`]): the outdoor
    /// fill light takes its hue ([`fill_hue`]).
    pub ambient: Option<Vec3>,
    /// The data's sunlight colour (sRGB, [`crate::WaterLook::sun`]): a low sun takes its hue
    /// ([`low_sun_hue`]).
    pub sun_light: Option<Vec3>,
    /// The data's cloud colour (sRGB, [`crate::WaterLook::clouds`]): the deck takes its hue
    /// ([`cloud_hue`]).
    pub clouds: Option<Vec3>,
    /// The mean opacity of the data's clear-weather cloud layer
    /// ([`crate::Renderer::set_cloud_layers`]); `None`: no layer.
    pub thin_clouds: Option<f32>,
    /// The mean opacity of the data's cloud texture of each weather type (0 each without
    /// it; [`crate::Renderer::set_cloud_layers`]); `None` until the layers are set.
    pub layer_means: Option<[f32; 3]>,
    pub settings: WeatherSettings,
    moon_cache: MoonSkyCache,
    /// The last [`horizon_radiance`] by its sun direction and sky (the game changes its
    /// lighting every few simulated seconds, not every frame).
    horizon_cache: Option<(Vec3, SkyDesc, Vec3)>,
    /// Luminance of the haze at the horizon (the fog's light, which the sea fades into; with
    /// no weather the sky just above the horizon with the night glows): the data sky's
    /// brightness reference (`data_sky`). Set by [`Self::prepare`].
    pub sky_horizon: f32,
    /// The length (m) one repeat of the cloud map covers, from the data's cloud dome
    /// (`Renderer::set_cloud_tile`); `None`: the deck kind's own ([`CloudKind::tile_m`]).
    pub cloud_tile_m: Option<f32>,
    /// The span (m) the data's cloud transition mask is laid over
    /// (`Renderer::set_cloud_transition`); `None`: no mask, the deck blends as a whole.
    pub cloud_wipe_span_m: Option<f32>,
    /// The lightning's light this frame (`Renderer::set_lightning`; radiance, linear RGB):
    /// added to the ambient, the fog's light and the light on the deck. Zero without a
    /// flash.
    pub flash: Vec3,
    /// The light and layer of the volumetric clouds this frame (set by [`Self::prepare`]).
    pub volume: CloudVolume,
    /// The fog patches' grid (`fog_patch_grid`), refilled as the camera moves far.
    pub fog_patch_grid: crate::fog_patch_grid::FogPatchGrid,
}

/// The volumetric clouds' layer and light (`pass::clouds`), from the same inputs as the
/// deck's (`documentation/rendering/clouds.md`).
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub(crate) struct CloudVolume {
    /// Unit direction towards the light on the layer: the sun, or the moon when it gives
    /// more light at the layer.
    pub light_dir: Vec3,
    /// That light's illuminance at the layer (linear), in the hue of the data's cloud
    /// colour and scaled as the overcast deck's light ([`OVERCAST_DECK_RADIANCE`]).
    pub light: Vec3,
    /// Thickness of the layer from the cloud base (m; [`CloudKind::thickness_m`]).
    pub thickness_m: f32,
    /// Extinction of the densest cloud (1/m; [`CLOUD_EXTINCTION_SCALE`]).
    pub extinction: f32,
}

/// The layer's full-density extinction over its mean (optical depth / thickness): the
/// eroded clouds fill about a third of a column on average, so a column through them then
/// has about the deck kind's optical depth. *Our fit* (stills against the flat deck).
const CLOUD_EXTINCTION_SCALE: f32 = 3.0;

impl CloudKind {
    /// Thickness of the volumetric layer above the base in metres. *Our fit* within the
    /// usual ranges (fair cumulus about 1 km, stratus under 1 km, nimbostratus 2 km and
    /// more).
    pub fn thickness_m(self) -> f32 {
        match self {
            Self::Broken => 700.0,
            Self::Overcast => 900.0,
            Self::Storm => 2000.0,
        }
    }
}

impl Weather {
    /// The volumetric layer's thickness, blended by [`Weather::cloud_mix`].
    pub fn cloud_thickness_m(&self) -> f32 {
        let (a, b) = (self.cloud_kind, self.cloud_kind.heavier());
        let t = self.cloud_mix.clamp(0.0, 1.0);
        a.thickness_m() + (b.thickness_m() - a.thickness_m()) * t
    }
}

impl WeatherState {
    pub fn set_settings(&mut self, s: WeatherSettings) {
        self.settings = s.sanitized();
    }

    /// Precipitation particles to draw this frame.
    pub fn particle_count(&self) -> u32 {
        let Some(w) = &self.weather else { return 0 };
        let max = match w.precipitation {
            PrecipitationKind::None => return 0,
            PrecipitationKind::Rain => MAX_RAIN_DROPS,
            PrecipitationKind::Snow => MAX_SNOW_FLAKES,
        };
        let i = w.precipitation_intensity.clamp(0.0, 1.0);
        (max * i * self.settings.precipitation_density).round() as u32
    }

    /// Rain splash instances and their strength (0 … 1) this frame: rain only, by its
    /// intensity and the precipitation density setting (`crate::storm`).
    pub fn splashes(&self) -> (u32, f32) {
        let Some(w) = self
            .weather
            .as_ref()
            .filter(|w| w.precipitation == PrecipitationKind::Rain)
        else {
            return (0, 0.0);
        };
        let i = w.precipitation_intensity.clamp(0.0, 1.0);
        let n = (crate::storm::MAX_SPLASHES * i * self.settings.precipitation_density).round();
        (n as u32, i.sqrt())
    }

    /// The lighting under this weather and night sky, and the uniform block.
    pub fn prepare(&mut self, lighting: &Lighting) -> (Lighting, WeatherUniforms) {
        let night = self.night;
        let moon_sky_per_unit = night.map_or(Vec3::ZERO, |n| self.moon_sky(n.moon_direction));
        let horizon_clear = self.horizon_clear(lighting);
        let mut lit = *lighting;
        if let Some(c) = self.sun_light {
            lit.sun_color = low_sun_hue(lit.sun_color, lit.direction_to_sun, c);
        }
        let (l, mut u, volume) = prepare_with_volume(
            &lit,
            self.weather.as_ref(),
            night.as_ref(),
            moon_sky_per_unit,
            self.haze,
            horizon_clear,
            (self.cloud_tile_m, self.thin_clouds, self.clouds),
        );
        self.volume = volume;
        if let Some(hue) = self.ambient.and_then(fill_hue) {
            u.fill_tint = hue.extend(1.0).to_array();
        }
        let mut l = l;
        if let (Some(span), Some(w)) = (self.cloud_wipe_span_m, self.weather.as_ref())
            && span > 0.0
            && u.cloud_map[3] > 0.5
        {
            let dir = Vec2::new(w.wind.x, w.wind.z)
                .try_normalize()
                .unwrap_or(Vec2::X);
            u.wipe = [1.0, dir.x, dir.y, 1.0 / span];
        }
        if self.flash.max_element() > 0.0 && self.weather.is_some() {
            add_flash(&mut l, &mut u, self.flash);
        }
        let haze = luma(Vec3::new(u.fog_light[0], u.fog_light[1], u.fog_light[2]));
        self.sky_horizon = if haze > 0.0 {
            haze
        } else if u.night_sky[3] > 0.0 {
            let glow = luma(Vec3::new(u.night_sky[0], u.night_sky[1], u.night_sky[2]));
            u.night_sky[3] + glow * u.cloud_map2[3].max(0.0)
        } else {
            luma(horizon_clear)
        };
        let s = self.settings;
        if !s.clouds.on() {
            u.cloud_map[3] = 0.0;
            u.thin[0] = 0.0;
        }
        if !s.stars {
            u.stars_x[3] = 0.0;
        }
        if !s.rain_ripples {
            u.wind[3] = 0.0;
        }
        (l, u)
    }

    /// The clear sky just above the horizon ([`horizon_radiance`], cached), or the plain
    /// background's colour.
    fn horizon_clear(&mut self, lighting: &Lighting) -> Vec3 {
        let Background::Sky(desc) = lighting.background else {
            return lighting.sky_color;
        };
        let sun = lighting.direction_to_sun.try_normalize().unwrap_or(Vec3::Y);
        match self.horizon_cache {
            Some((s, d, h)) if s == sun && d == desc => h,
            _ => {
                let h = horizon_radiance(sun, &desc);
                self.horizon_cache = Some((sun, desc, h));
                h
            }
        }
    }

    fn moon_sky(&mut self, moon: Vec3) -> Vec3 {
        let elevation = moon.y.clamp(-1.0, 1.0).asin().to_degrees();
        let key = (elevation * 4.0).round() as i32;
        if self.moon_cache.key != Some(key) {
            let dir = sky::sun_direction(0.0, key as f32 / 4.0);
            let unit = SkyDesc {
                sun_illuminance: Vec3::ONE,
                ..SkyDesc::default()
            };
            self.moon_cache = MoonSkyCache {
                key: Some(key),
                irradiance: sky::sky_irradiance(MIN_ALTITUDE, dir, &unit),
            };
        }
        self.moon_cache.irradiance
    }
}

/// How much brighter than the light it adds the deck looks in a flash (the flash lights
/// the deck from inside and below). *Our choice* (no observation of the original's
/// lightning; the data's light has no strength in these units).
const FLASH_DECK_GAIN: f32 = 2.0;

/// A lightning flash's light `flash` (radiance) on the frame: the ambient from above and
/// (by the sea's albedo) below, the fog's light and the deck (`documentation/rendering/
/// storm.md`, "Lightning").
fn add_flash(l: &mut Lighting, u: &mut WeatherUniforms, flash: Vec3) {
    l.sky_color += flash;
    let albedo = match l.background {
        Background::Sky(desc) => desc.ground_albedo,
        Background::Color(_) => Vec3::splat(0.1),
    };
    l.ground_color += albedo * flash;
    let add = |v: &mut [f32; 4], c: Vec3| {
        v[0] += c.x;
        v[1] += c.y;
        v[2] += c.z;
    };
    add(&mut u.fog_light, flash);
    add(&mut u.cloud_light, flash * (PI * FLASH_DECK_GAIN));
}

/// Relative luminance (Rec. 709).
fn luma(c: Vec3) -> f32 {
    c.dot(Vec3::new(0.2126, 0.7152, 0.0722))
}

/// The lighting under `weather` and by the `night` sky, from the clear-sky `lighting`
/// (e.g. `Lighting::daylight`), plus the uniform block. Without either input it returns
/// `lighting` unchanged and a block that switches every weather term off.
///
/// What changes: the ambient gains the moonlit sky and the night glow, and under cloud
/// becomes the grey light through the deck; the ground light follows. The direct sun
/// colour stays the clear-sky one: the shaders dim it per pixel by the cloud shadow.
pub fn weather_lighting(
    lighting: &Lighting,
    weather: Option<&Weather>,
    night: Option<&NightSky>,
) -> Lighting {
    let mut state = WeatherState {
        weather: weather.copied(),
        night: night.copied(),
        ..WeatherState::default()
    };
    state.prepare(lighting).0
}

/// Height above the horizon (degrees) of the clear sky whose brightness the haze keeps at
/// least ([`haze_light`]), as the sea's body colours are measured against it
/// (`ocean::body_scale`).
const HAZE_HORIZON_DEG: f32 = 1.5;

/// Mean clear-sky radiance [`HAZE_HORIZON_DEG`] above the horizon over four azimuths.
fn horizon_radiance(sun: Vec3, desc: &SkyDesc) -> Vec3 {
    let el = HAZE_HORIZON_DEG.to_radians();
    (0..4)
        .map(|i| {
            let az = i as f32 * std::f32::consts::FRAC_PI_2 + 0.4;
            let dir = Vec3::new(el.cos() * az.sin(), el.sin(), -el.cos() * az.cos());
            sky::radiance(MIN_ALTITUDE, dir, sun, desc)
        })
        .sum::<Vec3>()
        / 4.0
}

/// The fog's isotropic in-scattered light `iso` (linear) with the hue of the data's haze
/// colour `haze_srgb` (the colour tables' `FogColor` by sun height and weather, which the
/// original's horizon shows: observed by an agent playing the original stock game,
/// 2026-12-13, `notes/observed/presentation/daylight.md`) and at least the brightness
/// `horizon` (luminance of the clear sky just above the horizon): the haze at the horizon
/// is then pale blue-grey by day, grey under a deck and blue at dusk, and never darker
/// than the sky over it. In fog (`fog_share` 1 from fog level 1, 0 for the clear day's haze,
/// [`fog_share`]) it is also no brighter than that sky ([`HAZE_OVER_HORIZON`]). Unchanged for
/// a black haze colour.
pub fn haze_light(iso: Vec3, haze_srgb: Vec3, horizon: f32, fog_share: f32) -> Vec3 {
    let lin = Vec3::new(
        srgb_channel_to_linear(haze_srgb.x),
        srgb_channel_to_linear(haze_srgb.y),
        srgb_channel_to_linear(haze_srgb.z),
    );
    let l = luma(lin);
    if l < 1e-4 {
        return iso;
    }
    let horizon = horizon.max(0.0);
    let clear = luma(iso).max(horizon);
    let capped = if horizon > 0.0 {
        clear.min(HAZE_OVER_HORIZON * horizon)
    } else {
        clear
    };
    let fog_share = fog_share.clamp(0.0, 1.0);
    // In fog the haze takes the colour's whole hue (the original's fog is the stored
    // colour), but not the night tables' near-pure blues.
    let full = fog_share * smoothstep(HAZE_FULL_HUE_LUMA.0, HAZE_FULL_HUE_LUMA.1, l);
    haze_hue_share(haze_srgb, HAZE_HUE + (1.0 - HAZE_HUE) * full)
        * (clear + (capped - clear) * fog_share)
}

/// How far the shared fog extinction `fog` is from the clear day's haze (0) to fog level 1
/// (1), log-linear in the visibility ([`haze_light`]).
pub fn fog_share(fog: f32) -> f32 {
    let k = visibility::KOSCHMIEDER as f32;
    let clear = visibility::CLEAR_AIR_EXTINCTION as f32;
    let v = k / (fog + clear).max(1e-9);
    let (v0, v1) = (FOG_LEVEL_VISIBILITY_M[0], FOG_LEVEL_VISIBILITY_M[1]);
    ((v0 / v).ln() / (v0 / v1).ln()).clamp(0.0, 1.0)
}

/// Brightest the haze's isotropic light gets over the horizon sky's luminance
/// ([`haze_light`]). *Our fit*: in the original fog (levels 1 and 2 at noon) the far sea
/// fades towards the colour of the sky at the horizon, not a brighter white (observed by an
/// agent playing the original stock game, `notes/observed/presentation/daylight.md`, "Fog
/// profile"); our fog's sunlit in-scatter was about twice as bright.
const HAZE_OVER_HORIZON: f32 = 1.0;

/// The hue ([`HAZE_HUE`] of it, no channel above [`HAZE_HUE_MAX`]) of a haze colour (sRGB):
/// only part of it, as the dark tables' near-pure blues (0, 2, 9 at night) would turn a
/// lifted night horizon saturated blue (the original's night horizon is near black).
fn haze_hue(haze_srgb: Vec3) -> Vec3 {
    haze_hue_share(haze_srgb, HAZE_HUE)
}

/// [`haze_hue`] with `share` of the colour's hue.
fn haze_hue_share(haze_srgb: Vec3, share: f32) -> Vec3 {
    let lin = Vec3::new(
        srgb_channel_to_linear(haze_srgb.x),
        srgb_channel_to_linear(haze_srgb.y),
        srgb_channel_to_linear(haze_srgb.z),
    );
    let l = luma(lin);
    if l < 1e-4 {
        return Vec3::ONE;
    }
    Vec3::ONE
        .lerp(lin / l, share)
        .min(Vec3::splat(HAZE_HUE_MAX))
}

/// The outdoor fill light's hue (linear, luminance 1) for the data's ambient light colour
/// `ambient_srgb` (the tables' `AmbientLightColor` by sun height and weather): [`FILL_HUE`]
/// of its hue, no channel above [`FILL_HUE_MAX`]. `None` for a black colour (no tint).
/// *Data* hue, our share: the tables' ambient is warm brown from 2° above to 2° below the
/// horizon (stock Atlantic 56, 29, 14 and 53, 30, 17), grey at 9° below and blue at night
/// (13, 19, 30), as the original's hulls are (observed by an agent playing the original
/// stock game, `notes/observed/presentation/daylight.md`: warm brown 31, 22, 15 at 04:00,
/// grey at 03:00, blue-grey at night).
pub fn fill_hue(ambient_srgb: Vec3) -> Option<Vec3> {
    unit_hue(ambient_srgb).map(|h| Vec3::ONE.lerp(h, FILL_HUE).min(Vec3::splat(FILL_HUE_MAX)))
}

/// The direct sun `sun_color` (linear) along `to_sun` with the hue of the data's sunlight
/// colour `sun_srgb` (the tables' `SunLightColor`, warm orange at 2°: stock Atlantic 221,
/// 171, 130; a cool white at 15°) blended in as the sun sinks below [`SUN_HUE_FROM_DEG`]
/// ([`SUN_HUE`] of it, full from [`SUN_HUE_FULL_DEG`]): the atmosphere model's low sun is a
/// deep red that turned the original's warm cream and brown hulls at sunrise and sunset
/// (observed by an agent playing the original stock game,
/// `notes/observed/presentation/daylight.md`: 117, 97, 78 lit at 05:00, 35, 24, 16 at
/// 20:00) bright orange-red. Same luminance; unchanged for a black colour.
pub fn low_sun_hue(sun_color: Vec3, to_sun: Vec3, sun_srgb: Vec3) -> Vec3 {
    let e = to_sun
        .normalize_or_zero()
        .y
        .clamp(-1.0, 1.0)
        .asin()
        .to_degrees();
    let t = ((SUN_HUE_FROM_DEG - e) / (SUN_HUE_FROM_DEG - SUN_HUE_FULL_DEG)).clamp(0.0, 1.0);
    let w = SUN_HUE * t * t * (3.0 - 2.0 * t);
    let l = luma(sun_color);
    if w <= 0.0 || l <= 0.0 {
        return sun_color;
    }
    let Some(hue) = unit_hue(sun_srgb) else {
        return sun_color;
    };
    (sun_color / l).lerp(hue, w) * l
}

/// Share of the sunlight colour's hue a low sun takes ([`low_sun_hue`]): all of it. *Our
/// fit* to the daylight comparison (the sources above): with 0.7 from 12° the lit hulls at
/// 05:00, 19:00 and 20:00 stayed warmer than the original's (148, 119, 89 against 117, 97,
/// 78 at 05:00; 44, 23, 16 against 35, 24, 16 at 20:00).
const SUN_HUE: f32 = 1.0;

/// Sun elevation (degrees) below which a low sun starts to take the sunlight colour's hue
/// ([`low_sun_hue`]). *Our fit* (above); the clear day from 07:00 on is above it.
const SUN_HUE_FROM_DEG: f32 = 20.0;

/// Sun elevation (degrees) from which a low sun takes [`SUN_HUE`] of the sunlight colour's
/// hue ([`low_sun_hue`]).
const SUN_HUE_FULL_DEG: f32 = 4.0;

/// A colour's hue (sRGB in, linear out, luminance 1); `None` for black.
fn unit_hue(srgb: Vec3) -> Option<Vec3> {
    let lin = Vec3::new(
        srgb_channel_to_linear(srgb.x),
        srgb_channel_to_linear(srgb.y),
        srgb_channel_to_linear(srgb.z),
    );
    let l = luma(lin);
    (l >= 1e-5).then(|| lin / l)
}

/// Share of the ambient colour's hue the fill light takes ([`fill_hue`]). *Our fit*: the
/// original's dawn hull (31, 22, 15) is less saturated than the table's ambient.
const FILL_HUE: f32 = 0.6;

/// Largest channel of [`fill_hue`] (per unit luminance).
const FILL_HUE_MAX: f32 = 2.0;

/// Largest channel of [`haze_hue`] (per unit luminance).
const HAZE_HUE_MAX: f32 = 1.4;

/// Luminance (linear) of the haze colour over which the fog takes all of its hue
/// ([`haze_light`]), from none at the first to all at the second. *Our choice*: the
/// original's fog is the tables' `FogColor` as stored (GWX 19:35 haze 116–126, 141–146,
/// 156–160 against the table's 126, 146, 160; GWX storm 62, 72, 80 as stored; observed by
/// an agent playing the original game with the GWX mod pack, `notes/observed/presentation/
/// clouds.md`), the night tables' blues (0, 2, 9) stay a share.
const HAZE_FULL_HUE_LUMA: (f32, f32) = (0.005, 0.03);

/// Share of the haze colour's hue the fog takes ([`haze_light`]).
const HAZE_HUE: f32 = 0.6;

fn srgb_channel_to_linear(c: f32) -> f32 {
    let c = c.clamp(0.0, 1.0);
    if c <= 0.04045 {
        c / 12.92
    } else {
        ((c + 0.055) / 1.055).powf(2.4)
    }
}

/// The least ambient multiplier of the fill light, per unit of [`Lighting::ambient_fill`]:
/// with the game's share of 0.5 the ambient on objects is at least 1.7 times the physical,
/// also under a full deck and at night, where the sun gives no fill (tuned on the daylight
/// comparison with the original, `notes/observed/presentation/daylight.md`: the overcast
/// hull about twice our physical ambient, the night hull just readable above black). The
/// floors below were fitted at a share of 0.35 and scaled by 0.7 when the share became 0.5,
/// so they stayed what they were.
const FILL_FLOOR: f32 = 1.4;

/// The fill floor's growth as the sun goes down (per unit of [`Lighting::ambient_fill`],
/// full with the sun 12° below the horizon): the original's night hull stays readable
/// against the sea (sRGB about 5, 8, 11 on a 7, 13, 17 sea), where our moonless sky light
/// alone leaves it black; at 21:00 and 03:00 (sun about 10° below) its hull is 9–10, which
/// a larger floor overshot under the display exposure.
const NIGHT_FILL_FLOOR: f32 = 3.5;

/// The fill floor's growth with the cloud cover (per unit of [`Lighting::ambient_fill`], full
/// under a full deck). *Our fit*: the original's overcast hull is nearly as bright as its sky
/// (74–82 under 84, 97, 107 at noon; `notes/observed/presentation/daylight.md`).
const OVERCAST_FILL_FLOOR: f32 = 2.1;

/// The fill multiplier's scale under a full overcast deck with the sun high
/// ([`overcast_shares`]): without rain, and in heavy rain (between them with the
/// rain's intensity). *Our fit* to the daylight comparison with the original
/// (`notes/observed/presentation/daylight.md`, "Sixth round"): its dry overcast noon tower is
/// 46-49 and hull 74-87, ours 65 and 92-97; its rain hulls are brighter than its dry overcast
/// ones (the rain's mist lights them), rain 2 tower 59-63 against ours 51. At a low sun
/// (19:00 overcast, ours already darker than the original's) none. Under the display
/// exposure (the data's sky as stored, `crate::exposure::display_exposure`) the noon hulls
/// need more fill, not less: dry overcast hull 74–82 in the original, ours 37 at a scale
/// of 1 and 53 at 2.
const OVERCAST_FILL_SCALE: (f32, f32) = (2.0, 2.0);

/// Sine of the sun's height over which the overcast fits ([`OVERCAST_FILL_SCALE`],
/// [`OVERCAST_SKY_SEEN`]) come in: none below 15°, all from 35°.
const OVERCAST_SUN: (f32, f32) = (0.26, 0.57);

/// The overcast sky as seen (the sky pass only, not its reflection or the light it passes
/// down) under a full deck without precipitation or fog and with the sun high
/// ([`overcast_shares`]). *Our fit* to the daylight comparison with the original
/// (`notes/observed/presentation/daylight.md`, "Sixth round"): its dry overcast noon sky is
/// 84, 97, 107 over a sea like ours, where ours was 130, 141, 150; with rain its share goes
/// with the intensity (the rain's mist is the horizon there: rain 2 and the storm already
/// matched); at a low sun (19:00 overcast, ours darker than the original's) and in fog none.
/// Only for the model sky: the data's sky picture is shown as stored (its overcast band
/// is the tables' fog colour, the original's 84, 97, 107), so the renderer clears it there.
const OVERCAST_SKY_SEEN: f32 = 0.45;

/// The fill's least ambient on a vertical surface relative to the horizon sky's light
/// (π × its radiance), per unit of [`Lighting::ambient_fill`]. *Our fit* to the daylight
/// comparison with the original (`notes/observed/presentation/daylight.md`): a hull keeps
/// its detail against the sky and the sea through twilight (the original's hull about 0.1–0.2
/// of the sky's linear brightness at 03:00 and 04:00, brown-lit at dawn), where our
/// physical ambient fell far faster than the sky at the horizon and hulls went black from
/// 19:00 to 05:00. The water body follows the horizon the same way (`ocean::body_scale`).
const HORIZON_FILL: f32 = 0.525;

/// The frame's ambient multiplier on outdoor objects for the fill share `share`
/// ([`Lighting::ambient_fill`]): the hemisphere ambient on a vertical surface,
/// `π (sky + ground) / 2`, is raised to at least `share` × the direct sun's irradiance
/// (`sun_transmittance`: the clouds' mean share of it), to at least `share` ×
/// [`HORIZON_FILL`] × π × `horizon` (the luminance of the sky just above the horizon; 0 for
/// none), and by at least `share` × [`FILL_FLOOR`] (more as the sun sets,
/// [`NIGHT_FILL_FLOOR`], and under the cloud `cover`, [`OVERCAST_FILL_FLOOR`]). Returns the extra factor `m` (the shader multiplies the ambient by
/// `1 + m`); 0 for a share of 0.
pub fn object_fill(
    lighting: &Lighting,
    sun_transmittance: f32,
    share: f32,
    horizon: f32,
    cover: f32,
) -> f32 {
    if share <= 0.0 {
        return 0.0;
    }
    let sun = luma(lighting.sun_color) * sun_transmittance.clamp(0.0, 1.0);
    let vertical = luma(PI * 0.5 * (lighting.sky_color + lighting.ground_color));
    let (from_sun, from_horizon) = if vertical > 1e-12 {
        (
            share * sun / vertical - 1.0,
            share * HORIZON_FILL * PI * horizon.max(0.0) / vertical - 1.0,
        )
    } else {
        (0.0, 0.0)
    };
    let sun_y = lighting.direction_to_sun.normalize_or_zero().y;
    let night = night_share(sun_y);
    from_sun.max(from_horizon).clamp(0.0, 50.0).max(
        share
            * (FILL_FLOOR
                + NIGHT_FILL_FLOOR * night
                + DAWN_FILL_FLOOR * dawn_share(sun_y)
                + OVERCAST_FILL_FLOOR * cover.clamp(0.0, 1.0)),
    )
}

/// The scale of the fill multiplier under the weather `w`'s deck with the sun at `sun_y` (sine
/// of its height): [`OVERCAST_FILL_SCALE`], 1 under broken clouds or a low sun.
fn overcast_fill_scale(w: &Weather, sun_y: f32) -> f32 {
    let (dry, wet) = overcast_shares(w, sun_y);
    let (dry_scale, wet_scale) = OVERCAST_FILL_SCALE;
    1.0 + (dry_scale - 1.0) * dry + (wet_scale - 1.0) * wet
}

/// The shares of a full overcast deck with the sun high (sine of its height from
/// [`OVERCAST_SUN`].0 to .1) without precipitation and with it (by its intensity).
fn overcast_shares(w: &Weather, sun_y: f32) -> (f32, f32) {
    let wet = if w.precipitation != PrecipitationKind::None {
        w.precipitation_intensity.clamp(0.0, 1.0)
    } else {
        0.0
    };
    let (lo, hi) = OVERCAST_SUN;
    let t = ((sun_y - lo) / (hi - lo)).clamp(0.0, 1.0);
    let deck = w.cloud_cover.clamp(0.0, 1.0) * w.overcast_blend() * t * t * (3.0 - 2.0 * t);
    (deck * (1.0 - wet), deck * wet)
}

/// The fill floor's growth just before sunrise and after sunset (per unit of
/// [`Lighting::ambient_fill`], full at [`dawn_share`] 1). *Our fit*: at 04:00 (sun 2.4° below
/// the horizon at the comparison's fitted position) the original's hull is a warm brown
/// (31, 22, 15) as bright as a third of the sea's light, where ours was near black; at
/// 21:00 (6.9° below) and 20:00 (1° above) ours already matched (observed by an agent
/// playing the original stock game, `notes/observed/presentation/daylight.md`). Refitted
/// under the display exposure (the data's sky as stored), where 5.6 lit the 04:00 hull at
/// 45, 32, 27.
const DAWN_FILL_FLOOR: f32 = 3.0;

/// How close the sun's height `sun_y` (sine of its elevation) is to the band just below the
/// horizon where hulls take the dawn fill ([`DAWN_FILL_FLOOR`]): 1 from 3° to 1° below, 0
/// above the horizon and from 5.5° below.
pub(crate) fn dawn_share(sun_y: f32) -> f32 {
    let e = sun_y.clamp(-1.0, 1.0).asin().to_degrees();
    let smooth = |a: f32, b: f32, x: f32| {
        let t = ((x - a) / (b - a)).clamp(0.0, 1.0);
        t * t * (3.0 - 2.0 * t)
    };
    smooth(-5.5, -3.0, e) * (1.0 - smooth(-1.0, 0.5, e))
}

/// How far into the night the sun's height `sun_y` (sine of its elevation) is: 0 with the
/// sun at or above the horizon, 1 from 12° below it (smooth between).
pub(crate) fn night_share(sun_y: f32) -> f32 {
    let t = (-sun_y / 12f32.to_radians().sin()).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// Share of the clear day's haze (fog level 0, [`FOG_LEVEL_VISIBILITY_M`]) that is drawn.
/// *Our fit* to the daylight comparison with the original (observed by an agent playing the
/// original stock game, `notes/observed/presentation/daylight.md`): the original's clear sky
/// is blue down to a pale band about 1° high and the sea stays dark teal up to a crisp
/// horizon; the full 20 km haze whitened the lowest 3° of sky and the sea within a few km.
/// The simulation's visibility is unchanged (the haze is mostly beyond what it decides).
/// Now all of it: the sky is the data's picture (not fogged; its band is the tables' fog
/// colour) and the original's far sea fades into that band (its sea 5 pixels below the
/// horizon at 08:00 141, 154, 165; ours 96, 115, 132 at 0.15 and 126, 138, 150 at 1).
pub const HAZE_DRAWN_SHARE: f32 = 1.0;

/// The fog extinction (1/m over the clear air's) the passes draw for the shared one `fog`:
/// all of it less the part of the clear day's haze that is not drawn ([`HAZE_DRAWN_SHARE`]),
/// so thicker fog keeps nearly its full extinction.
pub fn drawn_fog_extinction(fog: f32) -> f32 {
    let haze = (visibility::KOSCHMIEDER / f64::from(FOG_LEVEL_VISIBILITY_M[0])
        - visibility::CLEAR_AIR_EXTINCTION)
        .max(0.0) as f32;
    (fog - (1.0 - HAZE_DRAWN_SHARE) * haze.min(fog)).max(0.0)
}

/// The clear near range `R` of fog levels 1 to 3 as a multiple of their visibility: the fog's
/// depth is drawn × d / (d + R), with the extinction raised by (1 + R / V) so a dark object
/// keeps 2 % of its contrast at the shared visibility `V` (the watch's range, one table:
/// `FOG_LEVEL_VISIBILITY_M`). *Our fit* to the original's fog profile (observed by an agent
/// playing the original stock game, `notes/observed/presentation/daylight.md`, "Fog
/// profile": the sea's fog share 0.05 at 1.2 km, 0.16 at 2.9 km, 0.40 at 4.8 km, 0.73 at
/// 6.2 km in fog 1; nearly quadratic in the distance): ours 0.05, 0.25, 0.52, 0.69.
pub const FOG_NEAR_RANGE: f32 = 3.0;

/// The drawn fog for the shared fog extinction `fog` (1/m over the clear air's): its
/// extinction and its clear near range `R` (the fog's depth is drawn × d / (d + R)). The
/// clear day's haze and anything thinner as before ([`drawn_fog_extinction`],
/// [`FOG_NEAR_SHARE`]); from fog level 1 on, `R` = [`FOG_NEAR_RANGE`] × the visibility `V`
/// and the extinction `K (1 + R / V) / V`, so the picture's 2 % contrast range is `V`
/// (sea level, horizontal); between the clear day and level 1 log-log in the visibility.
pub fn drawn_fog(fog: f32) -> (f32, f32) {
    let k = visibility::KOSCHMIEDER as f32;
    let clear = visibility::CLEAR_AIR_EXTINCTION as f32;
    let v = k / (fog + clear).max(1e-9);
    let (v0, v1) = (FOG_LEVEL_VISIBILITY_M[0], FOG_LEVEL_VISIBILITY_M[1]);
    let thick = |v: f32| {
        (
            (k * (1.0 + FOG_NEAR_RANGE) / v - clear).max(0.0),
            FOG_NEAR_RANGE * v,
        )
    };
    if v >= v0 {
        return (drawn_fog_extinction(fog), (FOG_NEAR_SHARE * v).min(1.0e5));
    }
    if v <= v1 {
        return thick(v);
    }
    let haze = (k / v0 - clear).max(0.0);
    let a = (drawn_fog_extinction(haze).max(1e-9), FOG_NEAR_SHARE * v0);
    let b = thick(v1);
    let t = (v / v0).ln() / (v1 / v0).ln();
    let sigma = (a.0.ln() + (b.0.max(1e-9).ln() - a.0.ln()) * t).exp();
    (sigma, a.1 + (b.1 - a.1) * t)
}

/// Brightness of the overcast deck as seen, relative to the light it passes down (which
/// lights the sea and the hulls). *Art direction*, fitted to the daylight comparison with
/// the original (`notes/observed/presentation/daylight.md`): its overcast noon sky is
/// 84, 97, 107 (the stock tables' weather-2 `FogColor`) over a hull of about 74–82, about
/// 1.35 times the hull's linear brightness; ours was 3.7 times (133, 144, 153).
const OVERCAST_DECK_RADIANCE: f32 = 1.2;

/// The fog is drawn with its optical depth times `d / (d + R)`, `R` this share of its
/// visibility: about clear within a few hundred metres, the shared extinction far away (the
/// drawn visibility about 1.24 × the shared one). *Our fit*: in the original fog levels 1
/// and 2 barely change the view at 136 m (observed by an agent playing the original stock
/// game, `notes/observed/presentation/daylight.md`); its fog thickens with distance faster
/// than exponentially. The shared visibility table is unchanged (no long-range observation).
pub const FOG_NEAR_SHARE: f32 = 0.3;

/// Exposure multiplier under a full overcast deck (scaled by the cover and the overcast
/// texture's share). *Our fit*: the original's overcast noon is darker as a whole than its
/// clear noon (sky 84, 97, 107, hull 74–82, `notes/observed/presentation/daylight.md`),
/// where the auto-exposure alone lifted ours to sky 121–134 and hull 96.
const OVERCAST_EXPOSURE: f32 = 0.75;

/// Tint of the light under a full deck, linear (observation: the storm overcast's sRGB
/// 80, 85, 97 in linear ratios, normalised to luminance 1).
const OVERCAST_TINT: Vec3 = Vec3::new(0.88, 1.0, 1.32);

/// [`prepare_with_volume`] without the volumetric clouds' light.
#[cfg(test)]
fn prepare(
    lighting: &Lighting,
    weather: Option<&Weather>,
    night: Option<&NightSky>,
    moon_sky_per_unit: Vec3,
    haze: Option<Vec3>,
    horizon_clear: Vec3,
    deck: (Option<f32>, Option<f32>, Option<Vec3>),
) -> (Lighting, WeatherUniforms) {
    let (l, u, _) = prepare_with_volume(
        lighting,
        weather,
        night,
        moon_sky_per_unit,
        haze,
        horizon_clear,
        deck,
    );
    (l, u)
}

fn prepare_with_volume(
    lighting: &Lighting,
    weather: Option<&Weather>,
    night: Option<&NightSky>,
    moon_sky_per_unit: Vec3,
    haze: Option<Vec3>,
    horizon_clear: Vec3,
    (cloud_tile_m, thin_mean, cloud_color): (Option<f32>, Option<f32>, Option<Vec3>),
) -> (Lighting, WeatherUniforms, CloudVolume) {
    let mut u = WeatherUniforms::off();
    let mut l = *lighting;
    let mut volume = CloudVolume::default();
    if weather.is_none() && night.is_none() {
        l.ambient_fill = object_fill(&l, 1.0, lighting.ambient_fill, 0.0, 0.0);
        return (l, u, volume);
    }
    let sky_desc = match lighting.background {
        Background::Sky(s) => s,
        Background::Color(_) => SkyDesc::default(),
    };
    let sun = lighting.direction_to_sun.try_normalize().unwrap_or(Vec3::Y);
    let sun_top = luma(sky_desc.sun_illuminance).max(0.0);

    // Night: moon, its sky, the glow of the moonless sky, stars.
    let mut moon_ground = Vec3::ZERO;
    let mut moon_top = Vec3::ZERO;
    let mut moon_dir = Vec3::NEG_Y;
    let mut moon_sky = Vec3::ZERO;
    let night_sky = if night.is_some() {
        NIGHT_SKY_RATIO * sun_top + twilight_glow(sun.y, haze) * sun_top
    } else {
        Vec3::ZERO
    };
    if let Some(n) = night {
        moon_dir = n.moon_direction.try_normalize().unwrap_or(Vec3::NEG_Y);
        let phase = moon_phase_brightness(moon_phase_angle_deg(sun, moon_dir));
        moon_top = MOON_TINT * (sun_top * MOON_LIGHT_RATIO * phase * n.moon_light_scale.max(0.0));
        let unit = SkyDesc {
            sun_illuminance: Vec3::ONE,
            ..sky_desc
        };
        moon_ground = moon_top * sky::sun_at(MIN_ALTITUDE, moon_dir, &unit);
        moon_sky = moon_sky_per_unit * moon_top / PI;
        let radius = n.moon_angular_radius.clamp(1e-4, 0.1);
        let solid_angle = std::f32::consts::TAU * (1.0 - radius.cos());
        u.moon_dir = moon_dir.extend(radius.cos()).to_array();
        u.moon_light = moon_ground
            .extend(sun_top * MOON_SUN_RATIO / solid_angle)
            .to_array();
        u.moon_sky = moon_sky.extend(luma(moon_top)).to_array();
        let m = n.celestial_to_world;
        u.stars_x = m.x_axis.extend(sun_top * STAR_RATIO).to_array();
        u.stars_y = m.y_axis.extend(0.0).to_array();
        u.stars_z = m.z_axis.extend(0.0).to_array();
        u.night_sky = night_sky.extend(0.0).to_array();
    }
    let moon_up = moon_dir.y.max(0.0);
    let clear_sky = lighting.sky_color + moon_sky + night_sky;
    let albedo = sky_desc.ground_albedo;

    // Clouds: the light through the deck becomes the ambient under it.
    let (cover, tau, mut mean_t) = weather.map_or((0.0, 0.0, 1.0), |w| {
        (
            w.cloud_cover.clamp(0.0, 1.0),
            w.cloud_optical_depth(),
            w.mean_cloud_transmittance(),
        )
    });
    // The data's clear-weather layer: its mean opacity takes its share of the light.
    let thin = match (weather, thin_mean) {
        (Some(_), Some(m)) if m > 0.0 => thin_cloud_share(cover),
        _ => 0.0,
    };
    mean_t *= 1.0 - thin * thin_mean.unwrap_or(0.0).clamp(0.0, 1.0);
    let mut sky_color = clear_sky;
    // The sky's light under the deck (radiance), for the horizon under clouds.
    let mut under_deck = Vec3::ZERO;
    if let Some(w) = weather
        && (cover > 0.0 || thin > 0.0)
    {
        let base = w.cloud_base_m.clamp(50.0, 12_000.0);
        let sun_at_deck = sky::sun_at(base, sun, &sky_desc);
        let top = sun_at_deck * sun.y.max(0.0)
            + PI * (lighting.sky_color + moon_sky + night_sky)
            + moon_top * moon_up;
        // Two-stream diffuse transmittance of a slab with asymmetry g = 0.85 (physics).
        let diffuse = 1.0 / (1.0 + 0.75 * tau * (1.0 - 0.85));
        let under = top * diffuse / PI;
        // Cloud light is grey with a little blue left: the storm observation samples the
        // overcast at about RGB 80, 85, 97 (notes/observed/presentation/storm.md; tint = observation).
        let grey = Vec3::splat(luma(under)) * OVERCAST_TINT;
        let under = under.lerp(grey, 0.75);
        under_deck = under;
        sky_color = clear_sky.lerp(under, cover);
        // At night the deck keeps the night's base glow (the twilight and the moonless
        // sky's light, which stand in for the dark-adapted eye) and only takes the
        // moonlight away, greyed: *art direction* after the original, whose storm night
        // is as bright as its clear night (sea sRGB 7, 13, 17 against 7, 14, 18,
        // `notes/observed/presentation/daylight.md`). Physically the deck would dim it
        // 10-20 times, more than the exposure can make up, and the frame went black.
        let glow = lighting.sky_color + night_sky;
        let night_deck = glow.lerp(Vec3::splat(luma(glow)) * OVERCAST_TINT, cover);
        sky_color = sky_color.lerp(night_deck, night_share(sun.y));
        let drift = w.wind * CLOUD_DRIFT_FACTOR as f32;
        let tile = f64::from(cloud_tile_m.unwrap_or_else(|| w.cloud_kind.tile_m()));
        let t = w.time_s;
        let wrap = |v: f64, period: f64| v.rem_euclid(period) as f32;
        let ox = w.origin.x + f64::from(drift.x) * -t;
        let oz = w.origin.y + f64::from(drift.z) * -t;
        // The map is sampled at (position − drift·t) / tile.
        u.clouds = [cover, base, tau, w.overcast_blend()];
        u.cloud_map = [
            wrap(ox / tile, 1.0),
            wrap(oz / tile, 1.0),
            1.0 / tile as f32,
            1.0,
        ];
        u.cloud_map2 = [
            wrap(ox / (tile * MACRO_TILES), 1.0),
            wrap(oz / (tile * MACRO_TILES), 1.0),
            mean_t,
            0.0,
        ];
        // Multiple scattering in the deck greys its underside like the light under it.
        let top_grey = Vec3::splat(luma(top)) * OVERCAST_TINT;
        // The overcast deck seen is dimmer than the light it lets through
        // ([`OVERCAST_DECK_RADIANCE`]); broken clouds keep their white.
        let seen = 1.0 + (OVERCAST_DECK_RADIANCE - 1.0) * w.overcast_blend();
        let light = top.lerp(top_grey, 0.75) * seen;
        let light = cloud_color.map_or(light, |c| cloud_hue(light, c));
        u.cloud_light = light.extend(0.0).to_array();
        u.cloud_sun = sun_at_deck.extend(0.0).to_array();
        u.thin = [thin, 0.0, 0.0, 0.0];
        // The volume's direct light: the sun, or the moon once it gives more at the layer.
        let moon_at_deck = if moon_top.max_element() > 0.0 {
            let unit = SkyDesc {
                sun_illuminance: Vec3::ONE,
                ..sky_desc
            };
            moon_top * sky::sun_at(base, moon_dir, &unit)
        } else {
            Vec3::ZERO
        };
        let (light_dir, direct) =
            if luma(moon_at_deck) * moon_up > luma(sun_at_deck) * sun.y.max(0.0) {
                (moon_dir, moon_at_deck)
            } else {
                (sun, sun_at_deck)
            };
        let direct = direct * seen;
        let thickness_m = w.cloud_thickness_m();
        volume = CloudVolume {
            light_dir,
            light: cloud_color.map_or(direct, |c| cloud_hue(direct, c)),
            thickness_m,
            extinction: tau * CLOUD_EXTINCTION_SCALE / thickness_m,
        };
    }
    let ground_light = lighting.sun_color * sun.y.max(0.0) * mean_t
        + moon_ground * moon_up * mean_t
        + PI * sky_color;
    let ground_color = match lighting.background {
        Background::Sky(_) => albedo * ground_light / PI,
        Background::Color(_) => {
            let before = luma(lighting.sun_color * sun.y.max(0.0) + PI * lighting.sky_color);
            lighting.ground_color * (luma(ground_light) / before.max(1e-9))
        }
    };
    l.sky_color = sky_color;
    l.ground_color = ground_color;
    if let Some(w) = weather {
        l.exposure *= 1.0 + (OVERCAST_EXPOSURE - 1.0) * cover * w.overcast_blend();
    }
    // The clear sky just above the horizon (mean of four azimuths, `horizon_clear`), with
    // the night glow: the fill's floor through twilight and the haze's least brightness.
    let horizon = luma((horizon_clear + night_sky + moon_sky).lerp(under_deck, cover));
    l.ambient_fill = object_fill(&l, mean_t, lighting.ambient_fill, horizon, cover);
    if let Some(w) = weather {
        l.ambient_fill *= overcast_fill_scale(w, sun.y);
    }
    u.night_sky[3] = horizon;
    // The sky's own gain on the twilight glow (minus 1; sky and reflections only).
    u.cloud_map2[3] = twilight_sky_gain(sun.y) - 1.0;

    if let Some(w) = weather {
        let (fog_shared, precip, spray) = w.extinctions();
        let (fog, near) = drawn_fog(fog_shared);
        let precip_height = w.cloud_base_m.clamp(100.0, 3000.0);
        u.fog = [
            fog,
            w.fog_height_m.clamp(10.0, 10_000.0),
            precip,
            precip_height,
        ];
        u.fog2 = [spray, SPRAY_HEIGHT_M, 1.0, near.min(1.0e5)];
        let (dry, _) = overcast_shares(w, sun.y);
        u.stars_y[3] = (1.0 - OVERCAST_SKY_SEEN) * dry * (1.0 - fog_share(fog_shared));
        // Fog lit by the sky and ground and, multiply scattered, by the sun and moon.
        const ALBEDO: f32 = 0.95;
        let diffuse_sun = (lighting.sun_color * sun.y.max(0.0) + moon_ground * moon_up) * mean_t;
        let mut iso = ALBEDO * (0.7 * sky_color + 0.3 * ground_color + diffuse_sun / (2.0 * PI));
        if let (Some(h), Background::Sky(_)) = (haze, lighting.background) {
            iso = haze_light(iso, h, luma(horizon_clear) * mean_t, fog_share(fog_shared));
        }
        // The sun forward-scattered round its direction only in fog: the clear day's haze
        // is as bright towards the sun as away from it, as the original's horizon is
        // (`FogColor`, 166, 176, 187 both ways at 08:00 and 16:00; ours 207 into the sun;
        // *our fit*, `notes/observed/presentation/daylight.md`, "Sixth round").
        // How far fog veils the data sky's clouds (`sky.wgsl`).
        u.thin[1] = fog_share(fog_shared);
        let forward = ALBEDO * 0.5 * mean_t * fog_share(fog_shared);
        u.fog_light = iso.extend(forward).to_array();
        let i = w.precipitation_intensity.clamp(0.0, 1.0);
        let kind = match w.precipitation {
            PrecipitationKind::None => 0.0,
            PrecipitationKind::Rain => 1.0,
            PrecipitationKind::Snow => 2.0,
        };
        u.precip = [
            kind,
            if kind > 0.0 { i } else { 0.0 },
            w.wetness.clamp(0.0, 1.0),
            w.time_s.rem_euclid(TIME_WRAP_S) as f32,
        ];
        let wind = Vec3::new(w.wind.x, 0.0, w.wind.z);
        let ripples = if w.precipitation == PrecipitationKind::Rain {
            i
        } else {
            0.0
        };
        u.wind = wind.extend(ripples).to_array();
    }
    (l, u, volume)
}

/// Share of the data's clear-weather cloud layer at cloud cover `cover` (0 … 1): all of it
/// in clear weather, none from half cover (the broken deck's weather type, mission
/// `Clouds` 1, cover 0.5). *Our reading*: the data has one cloud texture per weather type
/// (`CloudTextures`), the colour tables' weather types 0, 1, 2 follow the cover.
pub fn thin_cloud_share(cover: f32) -> f32 {
    (1.0 - 2.0 * cover.clamp(0.0, 1.0)).clamp(0.0, 1.0)
}

/// Largest edge of the cloud layers' texture array ([`cloud_layers`]): the largest of the
/// data's cloud textures (GWX's overcast is 2048²).
const CLOUD_LAYER_MAX_EDGE: u32 = 2048;

/// The data's cloud textures for the shaders (`weather.wgsl` `cloud_layer_tex`): one
/// square layer per weather type, as stored (sRGB colour, alpha the opacity), resampled to
/// the largest one's size; a missing texture is a clear layer. Returns the edge and the
/// layers' pixels.
pub fn cloud_layers(layers: &[Option<&TextureData>; 3]) -> (u32, Vec<Vec<u8>>) {
    let usable = |t: &&TextureData| {
        t.width > 0 && t.height > 0 && t.pixels.len() >= (t.width * t.height * 4) as usize
    };
    let edge = layers
        .iter()
        .flatten()
        .filter(|t| usable(t))
        .map(|t| t.width.max(t.height))
        .max()
        .unwrap_or(1)
        .next_power_of_two()
        .min(CLOUD_LAYER_MAX_EDGE);
    let pixels = layers
        .iter()
        .map(|l| match l.filter(usable) {
            Some(t) => crate::terrain::resample(t, edge, edge),
            None => vec![0; (edge * edge * 4) as usize],
        })
        .collect();
    (edge, pixels)
}

/// The mean opacity (alpha) of a cloud texture; `None` when it has none anywhere (stock's
/// clear-weather `Senin.tga` is fully clear: no layer is drawn).
pub fn thin_cloud_mean(map: &TextureData) -> Option<f32> {
    let n = map.pixels.len() / 4;
    let sum: u64 = map.pixels.chunks_exact(4).map(|p| u64::from(p[3])).sum();
    (sum > 0 && n > 0).then(|| sum as f32 / (n as f32 * 255.0))
}

/// The deck's light `light` (linear) in the hue of the data's cloud colour `clouds_srgb`
/// (the tables' `CloudsColor` by sun height and weather type), its luminance kept: white
/// by day leaves it as it is, the tables' pink at sunset (stock 175, 124, 122 at 2°) and
/// blue-grey at night tint it. Each channel at most [`CLOUD_HUE_MAX`] times the luminance.
/// *Data* hue; the original's sunset cloud streaks are 190, 150, 150 (observed,
/// `notes/observed/presentation/environment.md`).
pub fn cloud_hue(light: Vec3, clouds_srgb: Vec3) -> Vec3 {
    let Some(hue) = unit_hue(clouds_srgb) else {
        return light;
    };
    let tinted = light * Vec3::ONE.lerp(hue, CLOUD_HUE);
    let l = luma(tinted);
    if l <= 1e-12 {
        return light;
    }
    let out = tinted * (luma(light) / l);
    out.min(Vec3::splat(CLOUD_HUE_MAX * luma(light)))
}

/// Share of the cloud colour's hue the deck takes ([`cloud_hue`]). *Data*: all of it.
const CLOUD_HUE: f32 = 1.0;

/// Largest channel of [`cloud_hue`] per unit luminance.
const CLOUD_HUE_MAX: f32 = 2.0;

/// Size of the procedural cloud map (texels per edge).
const PROCEDURAL_SIZE: u32 = 256;

/// The cloud map the shaders read (`weather.wgsl`): RGBA8, linear, tiling.
/// R: broken-cloud density, equalised so that thresholding at 1 − cover covers that share
/// of the sky; G: overcast brightness detail (0 … 1); B: low-frequency variation (sampled
/// at a quarter of the scale, equalised); A: R² (its mips give the density's variance
/// inside a texel, for soft-edged blurred reflections of the deck).
///
/// `broken` is the data's partial-cloud texture (density in its alpha, Likely) and
/// `overcast` the overcast one (detail in its brightness); either may be `None` for the
/// procedural stand-in. Sizes may differ; the result has the larger one.
pub fn cloud_map(broken: Option<&TextureData>, overcast: Option<&TextureData>) -> TextureData {
    let size = [broken, overcast]
        .iter()
        .flatten()
        .map(|t| t.width.max(t.height))
        .max()
        .unwrap_or(PROCEDURAL_SIZE)
        .clamp(16, 2048)
        .next_power_of_two();
    let n = (size * size) as usize;
    let sample = |t: &TextureData, x: u32, y: u32, channel: usize| -> u8 {
        let tx = (x as u64 * t.width as u64 / size as u64) as usize;
        let ty = (y as u64 * t.height as u64 / size as u64) as usize;
        t.pixels
            .get((ty * t.width as usize + tx) * 4 + channel)
            .copied()
            .unwrap_or(0)
    };
    let usable = |t: &&TextureData| {
        t.width > 0 && t.height > 0 && t.pixels.len() >= (t.width * t.height * 4) as usize
    };
    let red = || {
        let mut r: Vec<f32> = match broken.filter(usable) {
            Some(t) => (0..n)
                .map(|i| f32::from(sample(t, i as u32 % size, i as u32 / size, 3)))
                .collect(),
            None => fbm(size, 0x51ed, 3, 0.55),
        };
        equalize(&mut r);
        r
    };
    let green = || {
        let mut g: Vec<f32> = match overcast.filter(usable) {
            Some(t) => (0..n)
                .map(|i| {
                    let (x, y) = (i as u32 % size, i as u32 / size);
                    let rgb = [0, 1, 2].map(|c| f32::from(sample(t, x, y, c)));
                    0.2126 * rgb[0] + 0.7152 * rgb[1] + 0.0722 * rgb[2]
                })
                .collect(),
            None => fbm(size, 0x0c3a, 2, 0.6),
        };
        normalize_percentiles(&mut g);
        g
    };
    let blue = || {
        let mut b = fbm(size, 0x7b17, 1, 0.5);
        equalize(&mut b);
        b
    };
    // The channels are independent: three threads (the data's 2048² maps take a while).
    let (r, g, b) = std::thread::scope(|s| {
        let g = s.spawn(green);
        let b = s.spawn(blue);
        let r = red();
        let join = |h: std::thread::ScopedJoinHandle<'_, Vec<f32>>| {
            h.join().unwrap_or_else(|p| std::panic::resume_unwind(p))
        };
        (r, join(g), join(b))
    });
    let mut pixels = Vec::with_capacity(n * 4);
    for i in 0..n {
        let q = |v: f32| (v.clamp(0.0, 1.0) * 255.0).round() as u8;
        // A: R², so the mips hold the mean square and the shader the density's spread
        // inside a texel (`wx_cloud_level_filtered`).
        pixels.extend_from_slice(&[q(r[i]), q(g[i]), q(b[i]), q(r[i] * r[i])]);
    }
    TextureData {
        label: "cloud map".into(),
        width: size,
        height: size,
        pixels,
        color_space: ColorSpace::Linear,
    }
}

/// Replaces values by their rank (0 … 1): a uniform distribution, so a threshold at `1 − c`
/// keeps the share `c`.
#[expect(clippy::float_cmp, reason = "ties are exactly equal values")]
fn equalize(v: &mut [f32]) {
    // Sorted by value (total order), ties by index: the order a stable sort by value
    // gives, as plain integers (much faster than comparing through the indices).
    let key = |x: f32| {
        let b = x.to_bits();
        if b >> 31 == 1 { !b } else { b | 0x8000_0000 }
    };
    let mut keyed: Vec<u64> = v
        .iter()
        .enumerate()
        .map(|(i, &x)| (u64::from(key(x)) << 32) | i as u64)
        .collect();
    keyed.sort_unstable();
    let order: Vec<u32> = keyed.into_iter().map(|k| k as u32).collect();
    let n = (v.len().max(2) - 1) as f32;
    let mut ranked = vec![0.0; v.len()];
    let mut i = 0;
    while i < order.len() {
        // Ties share their mean rank.
        let mut j = i;
        while j + 1 < order.len() && v[order[j + 1] as usize] == v[order[i] as usize] {
            j += 1;
        }
        let rank = (i + j) as f32 * 0.5 / n;
        for &k in &order[i..=j] {
            ranked[k as usize] = rank;
        }
        i = j + 1;
    }
    v.copy_from_slice(&ranked);
}

/// Stretches the 2nd … 98th percentile range to 0 … 1.
fn normalize_percentiles(v: &mut [f32]) {
    let mut sorted = v.to_vec();
    sorted.sort_by(f32::total_cmp);
    let at = |p: f32| sorted[((sorted.len() - 1) as f32 * p) as usize];
    let (lo, hi) = (at(0.02), at(0.98));
    let span = (hi - lo).max(1e-6);
    for x in v.iter_mut() {
        *x = ((*x - lo) / span).clamp(0.0, 1.0);
    }
}

/// Integer hash (PCG-style) to 0 … 1.
fn hash_pair(x: u32, y: u32, seed: u32) -> f32 {
    let mut h = x
        .wrapping_mul(0x8da6_b343)
        .wrapping_add(y.wrapping_mul(0xd816_3841))
        .wrapping_add(seed.wrapping_mul(0xcb1a_b31f));
    h ^= h >> 16;
    h = h.wrapping_mul(0x7feb_352d);
    h ^= h >> 15;
    h = h.wrapping_mul(0x846c_a68b);
    h ^= h >> 16;
    (h >> 8) as f32 / (1u32 << 24) as f32
}

/// Tiling fractal value noise on a `size`² grid: octaves from `base` cells per edge up,
/// each with `gain` of the previous amplitude.
fn fbm(size: u32, seed: u32, base: u32, gain: f32) -> Vec<f32> {
    let mut out = vec![0.0f32; (size * size) as usize];
    let mut cells = base.max(1);
    let mut amp = 1.0;
    while cells <= size / 2 {
        for y in 0..size {
            let fy = y as f32 * cells as f32 / size as f32;
            let (y0, ty) = (fy.floor() as u32, fy.fract());
            for x in 0..size {
                let fx = x as f32 * cells as f32 / size as f32;
                let (x0, tx) = (fx.floor() as u32, fx.fract());
                let h = |i: u32, j: u32| hash_pair(i % cells, j % cells, seed ^ cells);
                let s = |t: f32| t * t * (3.0 - 2.0 * t);
                let (sx, sy) = (s(tx), s(ty));
                let top = h(x0, y0) + (h(x0 + 1, y0) - h(x0, y0)) * sx;
                let bottom = h(x0, y0 + 1) + (h(x0 + 1, y0 + 1) - h(x0, y0 + 1)) * sx;
                out[(y * size + x) as usize] += amp * (top + (bottom - top) * sy);
            }
        }
        cells *= 2;
        amp *= gain;
    }
    out
}

fn smoothstep(e0: f32, e1: f32, x: f32) -> f32 {
    let t = ((x - e0) / (e1 - e0)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sky::sun_direction;

    #[test]
    fn clouds_setting_parses_and_the_cheap_settings_keep_the_flat_deck() {
        assert_eq!("volumetric".parse(), Ok(CloudQuality::Volumetric));
        assert_eq!("Flat".parse(), Ok(CloudQuality::Flat));
        assert_eq!("off".parse(), Ok(CloudQuality::Off));
        assert!("puffy".parse::<CloudQuality>().is_err());
        assert_eq!(WeatherSettings::default().clouds, CloudQuality::Flat);
        assert_eq!(WeatherSettings::LOW.clouds, CloudQuality::Flat);
        assert!(!CloudQuality::Off.on() && CloudQuality::Flat.on());
    }

    #[test]
    fn cloud_layer_thickness_blends_by_kind() {
        let mut w = Weather::preset(WeatherPreset::Partly);
        w.cloud_kind = CloudKind::Broken;
        w.cloud_mix = 0.0;
        assert_eq!(w.cloud_thickness_m(), CloudKind::Broken.thickness_m());
        w.cloud_mix = 1.0;
        assert_eq!(
            w.cloud_thickness_m(),
            CloudKind::Broken.heavier().thickness_m()
        );
    }

    #[test]
    fn mission_levels_map_to_weather() {
        let clear = Weather::from_mission(&MissionWeather::default());
        assert_eq!(clear.cloud_cover, 0.0);
        assert_eq!(clear.precipitation, PrecipitationKind::None);
        assert_eq!(clear.visibility_m, 20_000.0);

        let storm = Weather::from_mission(&MissionWeather {
            fog: 1,
            clouds: 2,
            precip: 2,
            wind_heading_deg: 90.0,
            wind_speed: 15.0,
            ..Default::default()
        });
        assert_eq!(storm.cloud_kind, CloudKind::Storm);
        assert_eq!(storm.precipitation, PrecipitationKind::Rain);
        assert_eq!(storm.precipitation_intensity, 1.0);
        assert_eq!(storm.visibility_m, FOG_LEVEL_VISIBILITY_M[1]);
        // Heading 90 = blowing towards the east, +X.
        assert!(storm.wind.abs_diff_eq(Vec3::new(15.0, 0.0, 0.0), 1e-4));
        assert!(storm.effective_visibility_m() < 1500.0);

        // Rain from a clear sky gets a deck; out-of-range levels clamp.
        let rain = Weather::from_mission(&MissionWeather {
            fog: 9,
            precip: 1,
            ..Default::default()
        });
        assert!(rain.cloud_cover >= 0.85 && rain.cloud_kind == CloudKind::Overcast);
        assert_eq!(rain.visibility_m, FOG_LEVEL_VISIBILITY_M[3]);

        let arctic = MissionWeather {
            clouds: 2,
            precip: 1,
            sea_type: Some(150),
            month: Some(1),
            ..Default::default()
        };
        assert_eq!(
            Weather::from_mission(&arctic).precipitation,
            PrecipitationKind::Snow
        );
        let summer = MissionWeather {
            month: Some(7),
            ..arctic
        };
        assert_eq!(
            Weather::from_mission(&summer).precipitation,
            PrecipitationKind::Rain
        );
    }

    #[test]
    fn visibility_from_extinction() {
        let fog = Weather::preset(WeatherPreset::Fog);
        let v = fog.effective_visibility_m();
        assert!((v - FOG_LEVEL_VISIBILITY_M[3]).abs() < 0.01 * v, "{v}");
        // The clear air alone is far clearer than any fog level.
        let clear = Weather::preset(WeatherPreset::Clear);
        assert!((clear.effective_visibility_m() - 20_000.0).abs() < 50.0);
    }

    #[test]
    fn presets_parse() {
        assert_eq!("Storm".parse(), Ok(WeatherPreset::Storm));
        assert!("hail".parse::<WeatherPreset>().is_err());
    }

    #[test]
    fn celestial_rotation_places_the_pole_and_the_meridian() {
        // At 50 N the celestial pole stands 50° above the northern horizon.
        let m = celestial_rotation(50.0, 123.0);
        let pole = m * Vec3::Z;
        let up = 50f32.to_radians();
        assert!(
            pole.abs_diff_eq(Vec3::new(0.0, up.sin(), -up.cos()), 1e-5),
            "{pole}"
        );
        // A star on the equator at RA = LST is on the meridian, due south, at 90 − φ.
        let lst = 123f32.to_radians();
        let star = m * Vec3::new(lst.cos(), lst.sin(), 0.0);
        let el = 40f32.to_radians();
        assert!(
            star.abs_diff_eq(Vec3::new(0.0, el.sin(), el.cos()), 1e-5),
            "{star}"
        );
        // Six sidereal hours later it sets due west (−X).
        let m6 = celestial_rotation(50.0, 123.0 + 90.0);
        let set = m6 * Vec3::new(lst.cos(), lst.sin(), 0.0);
        assert!(set.abs_diff_eq(Vec3::NEG_X, 1e-5), "{set}");
        assert!((m.determinant() - 1.0).abs() < 1e-5);
    }

    #[test]
    fn moon_phase_law() {
        assert!((moon_phase_brightness(0.0) - 1.0).abs() < 1e-6);
        // Quarter moon: about a tenth of full (the known opposition surge).
        let q = moon_phase_brightness(90.0);
        assert!((0.07..0.12).contains(&q), "{q}");
        assert!(moon_phase_brightness(170.0) < 0.01);
        let full = moon_phase_angle_deg(Vec3::Y, Vec3::NEG_Y);
        assert!(full < 1e-3);
    }

    #[test]
    fn no_weather_changes_nothing() {
        let l = Lighting::daylight(sun_direction(30.0, 40.0), SkyDesc::default());
        let (out, u) = prepare(
            &l,
            None,
            None,
            Vec3::ZERO,
            None,
            Vec3::ZERO,
            (None, None, None),
        );
        assert_eq!(out, l);
        assert_eq!(u, WeatherUniforms::off());
    }

    #[test]
    fn overcast_is_dimmer_and_greyer() {
        let l = Lighting::daylight(sun_direction(30.0, 40.0), SkyDesc::default());
        let clear = weather_lighting(&l, Some(&Weather::preset(WeatherPreset::Clear)), None);
        let over = weather_lighting(&l, Some(&Weather::preset(WeatherPreset::Overcast)), None);
        let storm = weather_lighting(&l, Some(&Weather::preset(WeatherPreset::Storm)), None);
        assert_eq!(clear.sky_color, l.sky_color);
        // The light under the deck: less than clear sky plus sun, grey, storms darker.
        let total = luma(l.sun_color * l.direction_to_sun.y + PI * l.sky_color);
        assert!(PI * luma(over.sky_color) < 0.5 * total);
        assert!(luma(storm.sky_color) < luma(over.sky_color));
        let blue = |c: Vec3| c.z / c.x;
        assert!(blue(over.sky_color) < blue(clear.sky_color));
        assert!(over.ground_color.max_element() < clear.ground_color.max_element());
    }

    #[test]
    fn the_moon_light_scale_scales_the_moonlight_only() {
        let sun = sun_direction(0.0, -30.0);
        let l = Lighting::daylight(sun, SkyDesc::default());
        let full_moon = NightSky::new(sun_direction(180.0, 40.0), 50.0, 0.0);
        let mut s = WeatherState {
            night: Some(full_moon),
            ..Default::default()
        };
        let (_, one) = s.prepare(&l);
        s.night = Some(NightSky {
            moon_light_scale: 3.2,
            ..full_moon
        });
        let (_, more) = s.prepare(&l);
        assert!((more.moon_light[0] / one.moon_light[0] - 3.2).abs() < 1e-3);
        // The disc keeps its radiance.
        assert_eq!(more.moon_light[3], one.moon_light[3]);
    }

    #[test]
    fn moonlight_brightens_the_night() {
        let sun = sun_direction(0.0, -30.0);
        let l = Lighting::daylight(sun, SkyDesc::default());
        let full_moon = NightSky::new(sun_direction(180.0, 40.0), 50.0, 0.0);
        let new_moon = NightSky::new(sun_direction(10.0, 40.0), 50.0, 0.0);
        let mut s = WeatherState {
            night: Some(full_moon),
            ..Default::default()
        };
        let (lit, u) = s.prepare(&l);
        s.night = Some(new_moon);
        let (dark, _) = s.prepare(&l);
        // The moonless glow is tuned to the observed night sky and the original draws no
        // moonlit scene, so the full moon adds far less than in nature (about 1.3× here).
        assert!(luma(lit.sky_color) > 1.15 * luma(dark.sky_color));
        assert!(u.moon_light[0] > 0.0 && u.moon_dir[3] > 0.99);
        // Even a moonless night is not pitch black (the glow of the night sky).
        assert!(dark.sky_color.min_element() > 0.0);
        // And far below daylight.
        let day = Lighting::daylight(sun_direction(0.0, 40.0), SkyDesc::default());
        assert!(luma(lit.sky_color) < 0.01 * luma(day.sky_color));
    }

    #[test]
    fn equalize_ranks_as_a_stable_sort_by_value() {
        // Values with ties, as the data's 8-bit channels have.
        let v: Vec<f32> = (0..5000u32)
            .map(|i| (hash_pair(i, 7, 3) * 40.0).floor())
            .collect();
        let mut order: Vec<u32> = (0..v.len() as u32).collect();
        order.sort_by(|&a, &b| v[a as usize].total_cmp(&v[b as usize]));
        let n = (v.len() - 1) as f32;
        let mut want = vec![0.0; v.len()];
        let mut i = 0;
        while i < order.len() {
            let mut j = i;
            while j + 1 < order.len() && v[order[j + 1] as usize] == v[order[i] as usize] {
                j += 1;
            }
            for &k in &order[i..=j] {
                want[k as usize] = (i + j) as f32 * 0.5 / n;
            }
            i = j + 1;
        }
        let mut got = v;
        equalize(&mut got);
        assert_eq!(got, want);
    }

    #[test]
    fn cloud_map_is_equalised_and_tiles() {
        let map = cloud_map(None, None);
        assert_eq!((map.width, map.height), (256, 256));
        let r: Vec<u8> = map.pixels.chunks(4).map(|p| p[0]).collect();
        let above = r.iter().filter(|&&v| v > 127).count() as f32 / r.len() as f32;
        assert!((above - 0.5).abs() < 0.02, "{above}");
        // From a data-like texture: density in alpha, any size.
        let tex = TextureData {
            label: "t".into(),
            width: 32,
            height: 32,
            pixels: (0..32 * 32)
                .flat_map(|i| [200, 210, 220, (i % 199) as u8])
                .collect(),
            color_space: ColorSpace::Srgb,
        };
        let m = cloud_map(Some(&tex), Some(&tex));
        assert_eq!(m.width, 32);
        assert_eq!(m.pixels.len(), 32 * 32 * 4);
    }

    #[test]
    fn particle_counts_follow_intensity_and_settings() {
        let mut s = WeatherState {
            weather: Some(Weather::preset(WeatherPreset::Storm)),
            ..Default::default()
        };
        assert_eq!(s.particle_count(), MAX_RAIN_DROPS as u32);
        s.set_settings(WeatherSettings::LOW);
        assert_eq!(s.particle_count(), 0);
        s.set_settings(WeatherSettings::default());
        s.weather = Some(Weather::preset(WeatherPreset::Overcast));
        assert_eq!(s.particle_count(), 0);
    }

    fn deg(e: f32) -> f32 {
        e.to_radians().sin()
    }

    #[test]
    fn fog_levels_are_drawn_to_the_shared_visibility() {
        let k = visibility::KOSCHMIEDER as f32;
        let clear = visibility::CLEAR_AIR_EXTINCTION as f32;
        let shared = |v: f32| k / v - clear;
        // The clear day's haze as before.
        let haze = shared(FOG_LEVEL_VISIBILITY_M[0]);
        let (h, near) = drawn_fog(haze);
        assert!((h - drawn_fog_extinction(haze)).abs() < 1e-9, "{h}");
        assert!((near - FOG_NEAR_SHARE * FOG_LEVEL_VISIBILITY_M[0]).abs() < 1.0);
        // Each fog level: 2 % contrast at its own visibility (the watch's range).
        for &v in &FOG_LEVEL_VISIBILITY_M[1..] {
            let (sigma, r) = drawn_fog(shared(v));
            let depth = (sigma + clear) * v * v / (v + r);
            assert!((depth - k).abs() < 0.01 * k, "{v}: {depth}");
        }
        // Monotonic and continuous over the whole range.
        let mut prev = 0.0;
        for i in 0..400 {
            let v = 30_000.0 * (0.98f32).powi(i);
            let (sigma, _) = drawn_fog(shared(v));
            assert!(sigma >= prev - 1e-9, "{v}: {sigma} < {prev}");
            assert!(prev == 0.0 || sigma < prev * 1.2 + 1e-6, "{v}: jump");
            prev = sigma;
        }
        // The original's fog 1 profile (the sea's fog share at 32 m eye height): about 0.05
        // at 1.2 km, 0.73 at 6.2 km.
        let (sigma, r) = drawn_fog(shared(FOG_LEVEL_VISIBILITY_M[1]));
        let share = |d: f32| 1.0 - (-sigma * (-32.0f32 / 200.0).exp() * d * d / (d + r)).exp();
        assert!((share(1_200.0) - 0.05).abs() < 0.02, "{}", share(1_200.0));
        assert!((share(6_200.0) - 0.73).abs() < 0.12, "{}", share(6_200.0));
    }

    #[test]
    fn fog_takes_the_horizon_brightness() {
        let haze = Vec3::new(0.65, 0.69, 0.73);
        let bright = Vec3::splat(2.0);
        // Clear day: never darker than the horizon, may be brighter.
        assert!(luma(haze_light(bright, haze, 1.0, 0.0)) > 1.5);
        assert!(luma(haze_light(Vec3::splat(0.2), haze, 1.0, 0.0)) > 0.99);
        // In fog: the horizon's brightness.
        assert!((luma(haze_light(bright, haze, 1.0, 1.0)) - 1.0).abs() < 1e-4);
        assert_eq!(fog_share(0.0), 0.0);
        let k = visibility::KOSCHMIEDER as f32;
        let clear = visibility::CLEAR_AIR_EXTINCTION as f32;
        assert!(fog_share(k / FOG_LEVEL_VISIBILITY_M[1] - clear) > 0.999);
    }

    #[test]
    fn twilight_glow_ends_between_ten_and_twelve_and_a_half_degrees() {
        let haze = Some(Vec3::new(0.17, 0.23, 0.29));
        assert!(twilight_glow(deg(-9.5), haze).max_element() > 0.0);
        assert_eq!(twilight_glow(deg(-13.0), haze), Vec3::ZERO);
        assert_eq!(twilight_glow(deg(3.0), haze), Vec3::ZERO);
        // The sky's own gain: none at dawn's 2.4° below, the full gain at 7° below.
        assert_eq!(twilight_sky_gain(deg(-2.4)), 1.0);
        assert!((twilight_sky_gain(deg(-7.0)) - TWILIGHT_SKY_GAIN).abs() < 1e-4);
        assert!(twilight_sky_gain(deg(-9.5)) < 2.0);
        // 03:00 (9.5° below) keeps the gain it had with the full gain 4 (about 1.47).
        assert!((twilight_sky_gain(deg(-9.5)) - 1.47).abs() < 0.03);
        assert!((twilight_sky_gain(deg(-7.7)) - TWILIGHT_SKY_GAIN).abs() < 1e-4);
        assert_eq!(twilight_sky_gain(deg(-11.0)), 1.0);
        // The dawn fill only just below the horizon.
        assert!(dawn_share(deg(-2.4)) > 0.99);
        assert_eq!(dawn_share(deg(1.0)), 0.0);
        assert_eq!(dawn_share(deg(-6.9)), 0.0);
    }

    #[test]
    fn data_colours_tint_the_fill_and_the_low_sun() {
        let c = |r: u8, g: u8, b: u8| Vec3::new(r as f32, g as f32, b as f32) / 255.0;
        // Stock Atlantic ambient: warm at 2°, blue at night; black: no tint.
        let dawn = fill_hue(c(56, 29, 14)).unwrap();
        assert!(dawn.x > 1.2 && dawn.x > dawn.y && dawn.y > dawn.z, "{dawn}");
        let night = fill_hue(c(13, 19, 30)).unwrap();
        assert!(night.z > night.y && night.y > night.x, "{night}");
        assert!((luma(night) - 1.0).abs() < 0.2);
        assert!(fill_hue(Vec3::ZERO).is_none());
        // A deep red low sun takes the table's orange; same luminance; a high sun keeps its
        // colour.
        let red = Vec3::new(3.0, 1.0, 0.2);
        let sun = c(221, 171, 130);
        let low = low_sun_hue(red, Vec3::new(0.0, deg(2.0), 1.0), sun);
        assert!((luma(low) - luma(red)).abs() < 1e-4);
        assert!(low.x / low.z < red.x / red.z, "{low}");
        assert_eq!(low_sun_hue(red, Vec3::new(0.0, deg(30.0), 1.0), sun), red);
        // All of the table's hue from 4° down, part of it at 12°, none from 20° up.
        let hue = unit_hue(sun).unwrap();
        assert!((low / luma(low) - hue).abs().max_element() < 1e-4, "{low}");
        let mid = low_sun_hue(red, Vec3::new(0.0, deg(12.0), 1.0), sun);
        assert!(
            mid.x / mid.z < red.x / red.z && mid.x / mid.z > hue.x / hue.z,
            "{mid}"
        );
        let up = |e: f32| Vec3::new(0.0, e.to_radians().sin(), e.to_radians().cos());
        assert_eq!(low_sun_hue(red, up(20.5), sun), red);
        assert_ne!(low_sun_hue(red, up(19.0), sun), red);
        assert_eq!(
            low_sun_hue(red, Vec3::new(0.0, deg(2.0), 1.0), Vec3::ZERO),
            red
        );
    }

    #[test]
    fn thin_layer_is_the_clear_weather_type() {
        assert_eq!(thin_cloud_share(0.0), 1.0);
        assert!((thin_cloud_share(0.25) - 0.5).abs() < 1e-6);
        assert_eq!(thin_cloud_share(0.5), 0.0);
        assert_eq!(thin_cloud_share(1.0), 0.0);
    }

    #[test]
    fn cloud_layers_keep_the_textures_and_find_an_empty_layer() {
        let t = |w: u32, a: [u8; 2]| TextureData {
            label: String::new(),
            width: w,
            height: 1,
            pixels: [[200, 220, 240, a[0]], [0, 0, 0, a[1]]]
                .iter()
                .cycle()
                .take(w as usize)
                .flatten()
                .copied()
                .collect(),
            color_space: ColorSpace::Srgb,
        };
        assert_eq!(thin_cloud_mean(&t(2, [0, 0])), None);
        assert!((thin_cloud_mean(&t(2, [255, 51])).unwrap() - 0.6).abs() < 1e-6);
        let (a, b) = (t(2, [255, 51]), t(4, [10, 20]));
        let (edge, layers) = cloud_layers(&[Some(&a), None, Some(&b)]);
        assert_eq!((edge, layers.len()), (4, 3));
        assert!(layers.iter().all(|l| l.len() == 4 * 4 * 4));
        // The missing type is clear; the stored ones keep their colour and alpha.
        assert!(layers[1].iter().all(|&v| v == 0));
        assert_eq!(&layers[2][..4], &[200, 220, 240, 10]);
    }

    #[test]
    fn deck_takes_the_cloud_colour_hue_at_its_luminance() {
        let light = Vec3::new(2.0, 2.0, 2.2);
        // White by day: no change in hue.
        let day = cloud_hue(light, Vec3::ONE);
        assert!((day - light).abs().max_element() < 1e-5, "{day}");
        // The tables' sunset pink: redder, same luminance.
        let dusk = cloud_hue(light, Vec3::new(175.0, 124.0, 122.0) / 255.0);
        assert!((luma(dusk) - luma(light)).abs() < 1e-4);
        assert!(dusk.x > dusk.y && dusk.y < light.y, "{dusk}");
        // Black: no tint.
        assert_eq!(cloud_hue(light, Vec3::ZERO), light);
    }

    #[test]
    fn thin_layer_turns_the_deck_on_in_clear_weather() {
        let l = Lighting::daylight(sun_direction(160.0, 40.0), SkyDesc::default());
        let clear = Weather::preset(WeatherPreset::Clear);
        let off = prepare(
            &l,
            Some(&clear),
            None,
            Vec3::ZERO,
            None,
            Vec3::ZERO,
            (None, None, None),
        )
        .1;
        assert_eq!(off.cloud_map[3], 0.0);
        assert_eq!(off.thin[0], 0.0);
        let (lit, on) = prepare(
            &l,
            Some(&clear),
            None,
            Vec3::ZERO,
            None,
            Vec3::ZERO,
            (None, Some(0.1), None),
        );
        assert_eq!((on.cloud_map[3], on.thin[0]), (1.0, 1.0));
        // Its mean opacity takes its share of the sun.
        assert!((on.cloud_map2[2] - 0.9).abs() < 1e-5, "{:?}", on.cloud_map2);
        assert!(lit.ambient_fill.is_finite());
    }
}
