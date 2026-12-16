//! Dynamic weather (owner: weather; design in `documentation/simulation/sensors-light-weather.md`, "Weather").
//!
//! The weather is two layers:
//!
//! - **Levels** ([`Levels`], the mission file's own items: `Fog` 0..3, `Clouds` 0..2,
//!   `Precip` 0..2, wind speed and heading). Every weather interval (`WeatherRndInterval`
//!   hours, the data) a new target is drawn from the rules ([`WeatherRules`]): in a mission
//!   each item drifts at most as far from its start as its variation key allows (`FogRand`
//!   and friends; the manual: "how far clouds may drift from the start"), in a campaign
//!   patrol the items wander freely, pulled towards a regional, seasonal mean
//!   ([`Climate`], *guesses* from history). The packs' limits on fog and storms
//!   (`Tuning::bad_weather`, the packs' patch settings file (data) `Val22`/`Val23`) cut a run of fog or
//!   storm intervals short, and their weather timer starts at a random point of the first
//!   interval.
//! - **Conditions** ([`Conditions`]: fog visibility, cloud cover, deck, rain, wind, and the
//!   sea's own wind) follow the target at bounded rates, so nothing jumps: the sensors'
//!   visibility, the sky's cloud cover, the sea (rebuilt in small steps of its lagging wind;
//!   the wave field keeps its random numbers, so the surface changes gradually) and,
//!   through the snapshot ([`WeatherView`]), the picture and the sound.
//!
//! - **Position** ([`field`]): drifting fronts over the region's weather, so the
//!   conditions differ from place to place; "here" is the player's position, and every
//!   consumer above reads the weather there ([`DynamicWeather::here`]); the sensors also
//!   read it at each observer and target ([`visibility_at`]).
//!
//! All randomness is a hash of the scenario seed and the interval's number, so the weather
//! does not depend on call order, and the whole state is the one struct [`DynamicWeather`]
//! (see [`DynamicWeather::saved`] / [`DynamicWeather::restore`] for saves).

use glam::DVec2;
use opensh_core::visibility::{self, Precipitation};
use opensh_ocean::SeaState;

use crate::event::{SimEvent, SimEventKind};
use crate::mission::Weather as Levels;
use crate::mission::mis::MisHeader;
use crate::sea;
use crate::sensors::daylight;
use crate::state::SimState;
use crate::time::{TICKS_PER_SECOND, Tick};
use crate::tuning::BadWeatherLimit;
pub use held::HeldWeather;

/// Strongest wind (m/s): the mission editor's limit ("m/s, max 15", stock manual) and the
/// data's largest `WindSpeed` (15 in all three sets); OAE's documentation also caps the
/// wind at 15 m/s.
pub const MAX_WIND: f64 = 15.0;
/// Shortest and longest weather interval (hours): the mission editor's range (stock
/// manual, "min: 2h, max: 96h"). The data has 0 and 1 in a few files; they are read as 2.
pub const INTERVAL_HOURS: (f64, f64) = (2.0, 96.0);
/// The weather interval of a campaign patrol (hours): `WeatherRndInterval` of the campaign
/// layers, 5 in every layer of all three sets (data).
pub const PATROL_INTERVAL_H: f64 = 5.0;
/// Wind (m/s) from which an interval counts as a storm for the packs' storm limit.
/// *Guess*: the top of a strong breeze (Beaufort 6 ends at 13.8 m/s), where deck work stops
/// on most boats of the packs (`StormConditions` 7–13 m/s).
pub const STORM_WIND: f64 = 12.0;
/// Wind a storm cut short by the packs' limit falls to (m/s). *Guess.*
pub const STORM_BREAK_WIND: f64 = STORM_WIND - 2.0;

/// How fast the wind follows its target (m/s per second; 2 m/s per hour). *Guess.*
pub const WIND_RATE: f64 = 2.0 / 3600.0;
/// How fast the wind veers or backs (degrees per second; 15° per hour). *Guess.*
pub const HEADING_RATE: f64 = 15.0 / 3600.0;
/// How fast fog forms or lifts: ln of the visibility per second (a factor of 40 in 30
/// minutes; the levels' whole range, 20 km to 2.1 km, in about 18). *Guess.*
pub const FOG_RATE: f64 = 3.689 / 1800.0;
/// How fast the cloud cover changes (share per second; half the sky per hour). *Guess.*
pub const CLOUD_RATE: f64 = 0.5 / 3600.0;
/// How fast the deck thickens or thins (deck steps per second; one per hour). *Guess.*
pub const DECK_RATE: f64 = 1.0 / 3600.0;
/// How fast rain sets in or stops (intensity per second; none to heavy in 20 minutes).
/// *Guess.*
pub const PRECIP_RATE: f64 = 1.0 / 1200.0;
/// Time constant (s) of the sea building up under a stronger wind: 3 hours. *Guess*
/// (physics: a wind sea needs hours to develop; a fully developed 15 m/s sea a day).
pub const SEA_RISE_S: f64 = 3.0 * 3600.0;
/// Time constant (s) of the sea going down after the wind drops: 6 hours (the swell
/// lingers). *Guess.*
pub const SEA_FALL_S: f64 = 6.0 * 3600.0;
/// The simulation's sea is rebuilt when its wind has moved this far from the built one
/// (m/s) ...
pub const SEA_STEP: f64 = 0.25;
/// ... or its heading this far (degrees).
pub const SEA_HEADING_STEP: f64 = 2.0;
/// Severity change from which the navigator reports the weather improving or worsening.
/// *Our choice.*
pub const REPORT_SEVERITY: f64 = 0.5;

/// How far a weather item may drift from its start: the mission's `FogRand`,
/// `CloudsRand`, `PrecipRand`, `WindRand` (0..2; the manual's dialog shows "Small Changes";
/// the other names are not known: 0 = none and 2 = large are *Likely* from the order).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Variation {
    /// Stays at the start.
    #[default]
    None,
    /// At most one level (wind: 3 m/s) from the start.
    Small,
    /// At most two levels (wind: 6 m/s) from the start.
    Large,
}

impl Variation {
    /// The variation of a `*Rand` value (out of range clamped).
    pub fn from_level(v: i64) -> Self {
        match v {
            ..=0 => Self::None,
            1 => Self::Small,
            _ => Self::Large,
        }
    }

    /// Levels the item may move from its start.
    pub fn reach(self) -> i64 {
        match self {
            Self::None => 0,
            Self::Small => 1,
            Self::Large => 2,
        }
    }

    /// Metres per second the wind may move from its start. *Guess.*
    pub fn wind_reach(self) -> f64 {
        match self {
            Self::None => 0.0,
            Self::Small => 3.0,
            Self::Large => 6.0,
        }
    }

    /// Largest wind change at one interval (m/s). *Guess.*
    pub fn wind_step(self) -> f64 {
        match self {
            Self::None => 0.0,
            Self::Small => 2.0,
            Self::Large => 3.0,
        }
    }

    /// Chance that a level item changes (one level) at an interval. *Guess.*
    pub fn change_chance(self) -> f64 {
        match self {
            Self::None => 0.0,
            Self::Small => 0.5,
            Self::Large => 0.7,
        }
    }
}

/// How the targets are drawn.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Drift {
    /// A mission: each item within its variation of the start.
    #[default]
    Mission,
    /// A campaign patrol: every item free, pulled towards the [`Climate`] (the manual calls
    /// the mission weather unimportant for campaign data; the campaign layers' variation
    /// keys are all 0, yet the packs limit fog and storms there).
    Patrol,
}

/// The weather rules of a scenario.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct WeatherRules {
    /// Seconds between weather changes.
    pub interval_s: f64,
    /// Fog variation.
    pub fog: Variation,
    /// Cloud variation.
    pub clouds: Variation,
    /// Precipitation variation.
    pub precip: Variation,
    /// Wind speed variation (the heading has no variation key; it stays in a mission).
    pub wind: Variation,
    /// Mission or patrol.
    pub drift: Drift,
}

impl Default for WeatherRules {
    /// Fixed weather (no item varies).
    fn default() -> Self {
        Self {
            interval_s: INTERVAL_HOURS.0 * 3600.0,
            fog: Variation::None,
            clouds: Variation::None,
            precip: Variation::None,
            wind: Variation::None,
            drift: Drift::Mission,
        }
    }
}

impl WeatherRules {
    /// The rules of a mission header (`WeatherRndInterval` clamped to the editor's 2..96 h;
    /// the variation keys).
    pub fn from_header(h: &MisHeader) -> Self {
        let [fog, clouds, precip, wind] = h.weather_rand.map(Variation::from_level);
        Self {
            interval_s: interval_seconds(h.weather_interval_h),
            fog,
            clouds,
            precip,
            wind,
            drift: Drift::Mission,
        }
    }

    /// The rules of a campaign patrol with weather intervals of `interval_h` hours.
    pub fn patrol(interval_h: f64) -> Self {
        Self {
            interval_s: interval_seconds(interval_h),
            fog: Variation::Large,
            clouds: Variation::Large,
            precip: Variation::Large,
            wind: Variation::Large,
            drift: Drift::Patrol,
        }
    }

    /// True if the weather can change at all.
    pub fn changes(&self) -> bool {
        self.drift == Drift::Patrol
            || [self.fog, self.clouds, self.precip, self.wind]
                .iter()
                .any(|v| *v != Variation::None)
    }
}

/// Seconds of a `WeatherRndInterval` in hours, clamped to [`INTERVAL_HOURS`].
pub fn interval_seconds(hours: f64) -> f64 {
    let h = if hours.is_finite() { hours } else { 0.0 };
    h.clamp(INTERVAL_HOURS.0, INTERVAL_HOURS.1) * 3600.0
}

/// A sea region's weather in a month, for patrols. *Guesses* shaped by history
/// (`notes/history/weather-and-sea.md`: frequent winter gales in the North Atlantic and the
/// Arctic, fog in spring and summer where cold and warm water meet, a milder
/// Mediterranean); the data has no climate.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Climate {
    /// Mean wind (m/s) the patrol's wind is pulled towards.
    pub mean_wind: f64,
    /// Chance per interval that fog sets in (light winds only).
    pub fog_onset: f64,
}

/// The [`Climate`] of sea type `sea_type` (0 Atlantic, 80 Mediterranean, 150 Arctic; the
/// colour tables' region ids) in `month` (1..12); unknown: the Atlantic in spring.
pub fn climate(sea_type: Option<i64>, month: Option<u32>) -> Climate {
    let season = match month.unwrap_or(4) {
        12 | 1 | 2 => 0,
        6..=8 => 2,
        _ => 1,
    };
    let (winds, fog): ([f64; 3], [f64; 3]) = match sea_type {
        Some(80) => ([6.0, 5.0, 4.0], [0.03, 0.03, 0.02]),
        Some(visibility::ARCTIC_SEA_TYPE) => ([11.0, 9.0, 7.0], [0.06, 0.10, 0.12]),
        _ => ([10.0, 8.0, 6.0], [0.05, 0.12, 0.15]),
    };
    Climate {
        mean_wind: winds[season],
        fog_onset: fog[season],
    }
}

/// The continuous weather everything reads.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Conditions {
    /// Meteorological visibility of the fog or haze alone (m).
    pub fog_visibility_m: f64,
    /// Cloud cover 0..1.
    pub cloud_cover: f64,
    /// The deck: 0 broken cloud, 1 overcast, 2 storm deck (continuous between).
    pub deck: f64,
    /// Precipitation intensity 0..1.
    pub precip_intensity: f64,
    /// Wind speed (m/s).
    pub wind_speed: f64,
    /// Wind heading (compass degrees, the mission's convention).
    pub wind_heading_deg: f64,
    /// The wind the sea has grown to (m/s; lags the wind).
    pub sea_wind_speed: f64,
    /// The heading of the sea's wind (degrees).
    pub sea_wind_heading_deg: f64,
}

/// The deck of mission levels: storm deck with heavy precipitation, overcast with any
/// precipitation or full cloud, else broken cloud (the renderer's reading).
pub fn deck_of(clouds: i64, precip: i64) -> f64 {
    if precip >= 2 {
        2.0
    } else if precip >= 1 || clouds >= 2 {
        1.0
    } else {
        0.0
    }
}

impl Conditions {
    /// The conditions settled at `levels` (the sea fully grown).
    pub fn settled(levels: &Levels) -> Self {
        let wind = clean_wind(levels.wind_speed);
        let heading = clean_heading(levels.wind_heading_deg);
        Self {
            fog_visibility_m: visibility::fog_level_visibility(levels.fog),
            cloud_cover: daylight::cloud_cover(levels.clouds, levels.precip),
            deck: deck_of(levels.clouds, levels.precip),
            precip_intensity: visibility::precip_level_intensity(levels.precip),
            wind_speed: wind,
            wind_heading_deg: heading,
            sea_wind_speed: wind,
            sea_wind_heading_deg: heading,
        }
    }

    /// One step of `dt` seconds towards `target` at the bounded rates.
    pub fn advance(&mut self, target: &Conditions, dt: f64) {
        if dt.is_nan() || dt <= 0.0 {
            return;
        }
        let ln_vis = approach(
            self.fog_visibility_m.max(1.0).ln(),
            target.fog_visibility_m.max(1.0).ln(),
            FOG_RATE * dt,
        );
        self.fog_visibility_m = ln_vis.exp();
        self.cloud_cover = approach(self.cloud_cover, target.cloud_cover, CLOUD_RATE * dt);
        self.deck = approach(self.deck, target.deck, DECK_RATE * dt);
        self.precip_intensity = approach(
            self.precip_intensity,
            target.precip_intensity,
            PRECIP_RATE * dt,
        );
        self.wind_speed = approach(self.wind_speed, target.wind_speed, WIND_RATE * dt);
        self.wind_heading_deg = approach_angle(
            self.wind_heading_deg,
            target.wind_heading_deg,
            HEADING_RATE * dt,
        );
        let tau = if self.wind_speed > self.sea_wind_speed {
            SEA_RISE_S
        } else {
            SEA_FALL_S
        };
        let k = 1.0 - (-dt / tau).exp();
        self.sea_wind_speed += (self.wind_speed - self.sea_wind_speed) * k;
        let turn = signed_angle(self.sea_wind_heading_deg, self.wind_heading_deg);
        self.sea_wind_heading_deg =
            (self.sea_wind_heading_deg + turn * (1.0 - (-dt / SEA_RISE_S).exp())).rem_euclid(360.0);
    }
}

/// How bad mission levels are, for the navigator's "improving" / "worse" (fog and
/// precipitation one per level, clouds a half, wind one per 5 m/s). *Our choice.*
pub fn severity(l: &Levels) -> f64 {
    l.fog as f64 + 0.5 * l.clouds as f64 + l.precip as f64 + l.wind_speed / 5.0
}

/// True if levels count as a storm for the packs' limit ([`STORM_WIND`]).
pub fn is_storm(l: &Levels) -> bool {
    l.wind_speed >= STORM_WIND
}

/// The nearest mission levels of conditions `c` (the radio's weather report): fog by the
/// level whose visibility is nearest on a log scale, clouds and precipitation by the
/// nearest level, the wind as it is.
pub fn levels_of(c: &Conditions) -> Levels {
    let fog = visibility::FOG_LEVEL_VISIBILITY_M
        .iter()
        .enumerate()
        .min_by(|a, b| {
            let d = |v: f64| (v.ln() - c.fog_visibility_m.max(1.0).ln()).abs();
            d(*a.1).total_cmp(&d(*b.1))
        })
        .map_or(0, |(i, _)| i as i64);
    Levels {
        fog,
        clouds: (c.cloud_cover * 2.0).round().clamp(0.0, 2.0) as i64,
        precip: (c.precip_intensity * 2.0).round().clamp(0.0, 2.0) as i64,
        wind_speed: c.wind_speed,
        wind_heading_deg: c.wind_heading_deg,
    }
}

/// The weather for the outside world (snapshot): what the game draws and reports.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct WeatherView {
    /// The levels the weather is turning to (the navigator's report).
    pub levels: Levels,
    /// The continuous conditions here (at the player) now.
    pub conditions: Conditions,
    /// What falls (rain, or snow in the Arctic outside summer).
    pub precipitation: Precipitation,
    /// Sea-level visibility from fog, precipitation and spray (m): the sensors' cap.
    pub visibility_m: f64,
    /// The simulation's sea state (the renderer must draw the same).
    pub sea: Option<SeaState>,
    /// Sea type (region) of the weather.
    pub sea_type: Option<i64>,
    /// Month 1..12.
    pub month: Option<u32>,
    /// The weather can change in this scenario.
    pub changing: bool,
    /// Values held by the debug panel ([`held`]), if any.
    pub held: Option<HeldWeather>,
    /// The fog patches (`opensh_core::fog_patches`), as patchy as the fog here: the
    /// renderer thickens and thins its fog by them where the sensors do.
    pub fog_patches: opensh_core::fog_patches::FogPatches,
    /// The night's look (the data set's moonlight and night fog distances,
    /// `sensors::factors::night_look`; the snapshot fills it): the drawn moonlight's
    /// multiple and the factor on the drawn fog's visibility, as the watch's.
    pub night: crate::sensors::factors::NightLook,
}

/// What a save needs to resume the weather (the rules come from the scenario again).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SavedWeather {
    /// The start levels (the mission's drift is anchored to them).
    pub start: Levels,
    /// The target levels.
    pub target: Levels,
    /// The conditions now.
    pub now: Conditions,
    /// Tick of the next weather change, if scheduled.
    pub next_change: Option<u64>,
    /// Weather changes so far.
    pub changes: u64,
    /// Consecutive intervals with fog and with a storm.
    pub runs: (u32, u32),
    /// Sea type and month of the region.
    pub region: (Option<i64>, Option<u32>),
    /// Tick of the last update of the conditions.
    pub last_update: Option<u64>,
    /// The fronts' drift, anchor and "here".
    pub field: field::FieldState,
}

/// The scenario's weather (`SimState::weather`).
#[derive(Debug, Clone, PartialEq)]
pub struct DynamicWeather {
    rules: WeatherRules,
    start: Levels,
    target: Levels,
    now: Conditions,
    sea_type: Option<i64>,
    month: Option<u32>,
    next_change: Option<Tick>,
    changes: u64,
    fog_run: u32,
    storm_run: u32,
    /// Changes forced from outside (tools, scripts), by time.
    forced: Vec<(Tick, Levels)>,
    /// The sea wind (speed, heading) the simulation's sea was last built for.
    sea_built: (f64, f64),
    /// What was last written into the sensors and the sky (visibility, cover).
    applied: (f64, f64),
    last_update: Option<Tick>,
    /// Weather by position ([`field`]).
    field: field::FieldState,
    /// Values held by the debug panel until released ([`held`]).
    held: Option<HeldWeather>,
}

impl Default for DynamicWeather {
    /// Fixed weather at the mission defaults (a value to load a save into).
    fn default() -> Self {
        Self::new(Levels::default(), WeatherRules::default())
    }
}

mod change;
mod dynamic;
pub mod field;
pub mod held;
pub mod local_sea;
mod save;
pub mod start;
mod tick;

use change::*;
pub use tick::*;

#[cfg(test)]
mod tests;
