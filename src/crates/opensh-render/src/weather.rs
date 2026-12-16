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
use opensh_core::color::{luminance, luminance_rgb, srgb_to_linear_rgb_clamped};
use opensh_core::fog_patches::FogPatches;
use opensh_core::math::smoothstep;
use opensh_core::visibility;

use crate::scene::{Background, ColorSpace, Lighting, TextureData};
use crate::sky::{self, MIN_ALTITUDE, SkyDesc};

mod cloud_noise;
use cloud_noise::*;
mod clouds;
pub use clouds::*;
mod lighting;
pub use lighting::*;
mod mission;
use mission::*;
mod night;
pub use night::*;
mod frame;
use frame::*;
mod settings;
pub use settings::*;
mod state;
pub(crate) use state::*;
#[cfg(test)]
mod tests;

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
