//! Weather and the night sky (`documentation/rendering/weather.md`, "Weather and night"): the
//! renderer's inputs ([`Weather`], [`NightSky`], [`WeatherSettings`]), the mapping from the
//! mission's weather levels ([`Weather::from_mission`]), and the CPU side of the shading:
//! the lighting under clouds and by the moon, and the uniform block that `weather.wgsl`
//! reads.
//!
//! Engine-neutral like the rest of the renderer: directions in the engine frame (+Y up, north −Z, east +X), metres, seconds. Sun and moon positions come from the caller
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
mod stars;
pub(crate) use stars::{GpuStar, star_grid};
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
    /// in the world when the origin is moved. Zero for a fixed frame.
    pub origin: DVec2,
    /// Rain drops drawn at full strength: the data's sky scene `Rain` controller's
    /// `DropsNumber` (`opensh_world::storm::RainData::drops`); `None` without the data
    /// (tools, tests): [`MAX_RAIN_DROPS`]. See [`Weather::rain_drops_drawn`].
    pub rain_drops: Option<u32>,
}

/// Most rain drops drawn in a frame, whatever the data asks for (a performance cap, *ours*).
pub const MAX_RAIN_DROPS: u32 = 8000;

/// Drops of the distant rain at full strength (`documentation/rendering/storm.md`, "Distant
/// rain"; *ours*: the data's count fills only the air round the eye).
pub const DISTANT_RAIN_DROPS: u32 = 14_000;

impl Weather {
    /// Rain drops drawn this frame (0 without rain): the data's count at full strength
    /// ([`Self::rain_drops`]) × the drawn rain strength × `density` (the precipitation
    /// density setting, `WeatherSettings::precipitation_density`), at most
    /// [`MAX_RAIN_DROPS`]. A count as large as the data may hold only meets the cap.
    pub fn rain_drops_drawn(&self, density: f32) -> u32 {
        if self.precipitation != PrecipitationKind::Rain {
            return 0;
        }
        let full = self.rain_drops.unwrap_or(MAX_RAIN_DROPS) as f32;
        let strength = self.precipitation_intensity.clamp(0.0, 1.0);
        let density = if density.is_finite() {
            density.max(0.0)
        } else {
            0.0
        };
        (full * strength * density)
            .round()
            .min(MAX_RAIN_DROPS as f32) as u32
    }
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
    /// Month 1..12 of the mission date, if known (kept for callers; the weather drawn does
    /// not depend on it: rain in every month).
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

/// The rain's drop count and the storm's one value per frame.
#[cfg(test)]
mod storm_set_tests {
    use super::*;
    use crate::sky::sun_direction;

    fn rain(drops: Option<u32>, strength: f32) -> Weather {
        Weather {
            precipitation_intensity: strength,
            rain_drops: drops,
            ..Weather::preset(WeatherPreset::Storm)
        }
    }

    #[test]
    fn the_rain_draws_the_data_drops_by_its_strength_up_to_the_cap() {
        // The data's 2000 drops at full strength; half of them at half strength.
        assert_eq!(rain(Some(2000), 1.0).rain_drops_drawn(1.0), 2000);
        assert_eq!(rain(Some(2000), 0.5).rain_drops_drawn(1.0), 1000);
        // The density setting scales them; none without rain.
        assert_eq!(rain(Some(2000), 0.5).rain_drops_drawn(0.5), 500);
        assert_eq!(rain(Some(2000), 0.0).rain_drops_drawn(1.0), 0);
        let snow = Weather::preset(WeatherPreset::Snow);
        assert_eq!(snow.rain_drops_drawn(1.0), 0);
        // A large count meets the cap, however large.
        assert_eq!(
            rain(Some(20_000), 1.0).rain_drops_drawn(1.0),
            MAX_RAIN_DROPS
        );
        assert_eq!(
            rain(Some(u32::MAX), 1.0).rain_drops_drawn(4.0),
            MAX_RAIN_DROPS
        );
        assert_eq!(
            rain(Some(20_000), 0.5).rain_drops_drawn(1.0),
            MAX_RAIN_DROPS
        );
        assert_eq!(rain(Some(10_000), 0.5).rain_drops_drawn(1.0), 5000);
        // Without the data: the cap at full strength.
        assert_eq!(rain(None, 0.5).rain_drops_drawn(1.0), MAX_RAIN_DROPS / 2);
        // The precipitation pass draws that many.
        let s = WeatherState {
            weather: Some(rain(Some(2000), 0.5)),
            ..Default::default()
        };
        assert_eq!(s.particle_count(), 1000);
    }

    #[test]
    fn every_pass_reads_this_frames_storm() {
        let l = Lighting::daylight(sun_direction(30.0, 40.0), SkyDesc::default());
        let mut s = WeatherState::default();
        let mut frame = |w: Weather| {
            s.weather = Some(w);
            let (_, u) = s.prepare(&l);
            (u, s.volume)
        };
        let storm = rain(Some(2000), 0.8);
        let (u, volume) = frame(storm);
        // The frame block (sky, sea, fog, lights) and the clouds pass's layer: one weather.
        assert_eq!(u.clouds[3], storm.overcast_blend());
        assert_eq!(volume.storm, storm.storm_blend());
        assert_eq!((u.precip[0], u.precip[1]), (1.0, 0.8));
        assert_eq!(u.wind[3], 0.8, "the rain on the sea");
        assert!(u.fog[2] > 0.0, "the rain's haze");
        assert_eq!(volume.storm, 1.0);
        // The next frame's weather replaces every term: none keeps the storm's.
        let (u, volume) = frame(Weather::preset(WeatherPreset::Clear));
        assert_eq!((u.clouds[3], volume.storm), (0.0, 0.0));
        assert_eq!((u.precip[1], u.wind[3], u.fog[2]), (0.0, 0.0, 0.0));
        // Half way to a storm deck: the same share everywhere.
        let mixed = Weather {
            cloud_kind: CloudKind::Overcast,
            cloud_mix: 0.5,
            ..storm
        };
        let (u, volume) = frame(mixed);
        assert_eq!((u.clouds[3], volume.storm), (1.0, 0.5));
    }
}
