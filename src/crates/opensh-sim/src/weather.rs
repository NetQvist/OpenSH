//! Dynamic weather (owner: weather; design in `documentation/simulation/sensors-light-weather.md`, "Weather").
//!
//! The weather is two layers:
//!
//! - **Levels** ([`Levels`], the mission file's own items: `Fog` 0..3, `Clouds` 0..2,
//!   `Precip` 0..2, wind speed and heading). The weather changes in every mission and patrol
//!   whatever the mission file says (twoteam/behaviour_spec_two_team.md 5.1 (A)), at
//!   seasonal intervals ([`interval_hours`]): each change draws the wind over its whole
//!   range (above a floor), any heading, the cloud level, and the fog from the sky
//!   (5.2 (A)). The packs' limits on fog and storms (`Tuning::bad_weather`, the packs' patch
//!   settings file (data) `Val22`/`Val23`) cut a run of fog or storm intervals short, and
//!   their weather timer starts at a random point of the first interval.
//! - **Conditions** ([`Conditions`]: fog visibility, cloud cover, deck, rain, wind, and the
//!   sea's own wind) follow the target at bounded rates, so nothing jumps: the sensors'
//!   visibility, the sky's cloud cover, the sea (rebuilt in small steps of its lagging wind;
//!   the wave field keeps its random numbers, so the surface changes gradually) and,
//!   through the snapshot ([`WeatherView`]), the picture and the sound.
//!
//! - **Position**: none. The weather is uniform everywhere, with no fronts or patches
//!   (twoteam/behaviour_spec_two_team.md 5.3 (A)); [`DynamicWeather::here`] and
//!   [`DynamicWeather::conditions_at`] are the region's conditions at any place. Saves from
//!   before this keep loading: their old front keys are ignored.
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
/// The weather interval in mid-winter (hours): about four days
/// (twoteam/behaviour_spec_two_team.md 5.1 (A)).
pub const WINTER_INTERVAL_H: f64 = 96.0;
/// The weather interval in mid-summer (hours): about nine hours (5.1 (A)).
pub const SUMMER_INTERVAL_H: f64 = 9.0;
/// The shortest weather interval (hours): never under five (5.1 (A)).
pub const MIN_INTERVAL_H: f64 = 5.0;
/// Lowest wind of a weather change (m/s): about 0.5 (5.1 (A)).
pub const WIND_FLOOR: f64 = 0.5;
/// Lowest wind of a change in far northern and southern waters (m/s): about 7.5 in stock and
/// GWX (5.1 (A)); `Tuning::polar_wind_floor` carries the set's value (OAE about 5).
pub const POLAR_WIND_FLOOR: f64 = 7.5;
/// Wind (m/s) from which an interval counts as a storm for the packs' storm limit.
/// *Guess*: the top of a strong breeze (Beaufort 6 ends at 13.8 m/s), where deck work stops
/// on most boats of the packs (`StormConditions` 7–13 m/s).
pub const STORM_WIND: f64 = 12.0;
/// Wind a storm cut short by the packs' limit falls to (m/s). *Guess.*
pub const STORM_BREAK_WIND: f64 = STORM_WIND - 2.0;

/// How fast the wind follows its target (m/s per second): the whole 0–15 m/s range in five
/// minutes ("within minutes", twoteam/behaviour_spec_two_team.md 5.1 (A); the rate is ours).
pub const WIND_RATE: f64 = MAX_WIND / 300.0;
/// How fast the wind veers or backs (degrees per second): a half turn in five minutes (5.1
/// (A), "any direction ... within minutes"; the rate is ours).
pub const HEADING_RATE: f64 = 180.0 / 300.0;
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

/// How the targets are drawn.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, serde::Serialize, serde::Deserialize)]
pub enum Drift {
    /// No natural change (tools, tests and the museum; forced changes still work).
    #[default]
    Fixed,
    /// A mission: free changes at the seasonal intervals, whatever the mission file says.
    Mission,
    /// A campaign patrol: the same free changes (the patrol's region and month set the
    /// season and the polar wind floor).
    Patrol,
}

/// The weather rules of a scenario.
#[derive(Debug, Clone, Copy, PartialEq, Default, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct WeatherRules {
    /// Fixed, mission or patrol.
    pub drift: Drift,
}

impl WeatherRules {
    /// The rules of a mission: it changes whatever its header says (`WeatherRndInterval` and
    /// the `*Rand` keys are not used; twoteam/behaviour_spec_two_team.md 5.1 (A)).
    pub fn from_header(_h: &MisHeader) -> Self {
        Self {
            drift: Drift::Mission,
        }
    }

    /// The rules of a campaign patrol.
    pub fn patrol() -> Self {
        Self {
            drift: Drift::Patrol,
        }
    }

    /// True if the weather can change at all.
    pub fn changes(&self) -> bool {
        self.drift != Drift::Fixed
    }
}

/// Hours between weather changes in `month` (1..12; unknown: April): from [`WINTER_INTERVAL_H`] in
/// mid-winter (January) to [`SUMMER_INTERVAL_H`] in mid-summer (July) on a cosine of the
/// month, geometric between them, never under [`MIN_INTERVAL_H`] (5.1 (A); the curve and the
/// northern seasons are ours).
pub fn interval_hours(month: Option<u32>) -> f64 {
    let m = f64::from(month.unwrap_or(4).clamp(1, 12));
    let winter = 0.5 * (1.0 + (std::f64::consts::TAU * (m - 1.0) / 12.0).cos());
    let h = SUMMER_INTERVAL_H * (WINTER_INTERVAL_H / SUMMER_INTERVAL_H).powf(winter);
    h.max(MIN_INTERVAL_H)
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
#[derive(Debug, Clone, Copy, PartialEq, serde::Serialize, serde::Deserialize)]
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
}

/// The scenario's weather (`SimState::weather`).
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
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
pub mod held;
pub mod local_sea;
mod save;
pub mod start;
mod tick;

use change::*;
pub use tick::*;

#[cfg(test)]
mod tests;
